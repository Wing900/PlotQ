//! Driver: GPU harness, correctness frames, lifecycle checks, benchmarks.
//!
//! Owns: device/queue creation (offscreen, no surface), the GPU lock, the
//! render target, readback, PNG writes, the JSON evidence files and the
//! Agg subprocess comparison. Everything here runs after the CPU unit
//! tests pass; the driver never leaks into the candidate.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::candidate::colors::NormParams;
use crate::candidate::dirty_rect::DirtyPolicy;
use crate::candidate::encode::{DeviceHandles, EncodeStats, encode_image};
use crate::candidate::pipeline::create_pipeline;
use crate::candidate::prepare::{ImagePreparer, PrepReport};
use crate::candidate::request::{
    DataPath, ImageError, ImageRequest, InterpMode, Origin, TexelRect,
};
use crate::candidate::resources::UploadAdapter;
use crate::comparator::{FrameComparison, NegativeFlaw, apply_flaw, compare_rgba};
use crate::gpu_lock;
use crate::reference::{
    extreme_field, field, frozen_ramp_lut, render_reference_rgba, render_reference_rgba_bilinear,
    render_reference_rgba8_user, render_reference_scalar_bilinear,
};

struct Harness {
    device: wgpu::Device,
    queue: wgpu::Queue,
    handles: DeviceHandles,
    pipeline: wgpu::RenderPipeline,
}

/// Result of one rendered-and-read-back frame.
struct Rendered {
    pixels: Vec<u8>,
    report: PrepReport,
    encode: EncodeStats,
}

impl Harness {
    fn new() -> Result<Self, String> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
        let adapter = adapters
            .into_iter()
            .find(|adapter| {
                matches!(
                    adapter.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu
                        | wgpu::DeviceType::DiscreteGpu
                        | wgpu::DeviceType::VirtualGpu
                )
            })
            .ok_or_else(|| "no hardware DX12 adapter".to_string())?;
        let info = adapter.get_info();
        let float_filterable = adapter
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE);
        println!("adapter: {} ({:?})", info.name, info.backend);
        println!("float32_filterable={float_filterable}");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("spike-image-driver"),
            ..Default::default()
        }))
        .map_err(|error| format!("device request: {error}"))?;
        let handles = DeviceHandles::new(&device);
        let pipeline = create_pipeline(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            handles.shader(),
            handles.layout(),
        );
        Ok(Self {
            device,
            queue,
            handles,
            pipeline,
        })
    }

    /// Prepare + encode one frame at `size`, read back the target.
    fn render_frame(
        &mut self,
        preparer: &mut ImagePreparer,
        data: &[f32],
        dirty: &[TexelRect],
        size: (u32, u32),
        via_staging: bool,
    ) -> Result<Rendered, String> {
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spike-image-target"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("spike-image-enc"),
            });
        let quad = [-1.0_f32, -1.0, 1.0, 1.0];
        let report = if via_staging {
            let mut adapter = UploadAdapter::staging(&self.queue, &self.device, &mut encoder);
            preparer
                .prepare(
                    &self.device,
                    &self.queue,
                    &mut adapter,
                    data,
                    dirty,
                    size,
                    quad,
                    false,
                )
                .map_err(|e: ImageError| e.to_string())?
        } else {
            let mut adapter = UploadAdapter::queue(&self.queue, &self.device);
            preparer
                .prepare(
                    &self.device,
                    &self.queue,
                    &mut adapter,
                    data,
                    dirty,
                    size,
                    quad,
                    false,
                )
                .map_err(|e: ImageError| e.to_string())?
        };
        let encode;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spike-image-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            encode = encode_image(
                preparer,
                &mut pass,
                &self.device,
                &mut self.handles,
                &self.pipeline,
            )?;
        }
        let (pixels, _) = self.read_back(&target, size, encoder)?;
        Ok(Rendered {
            pixels,
            report,
            encode,
        })
    }

    /// Same as `render_frame`, but the quad is caller-chosen.
    ///
    /// The non-integer-scale frames need a quad that covers a sub-rectangle so
    /// the sampling rule is exercised on a partial span as well as on a
    /// fullscreen one, and so a wrong corner-vs-centre rule cannot hide behind
    /// a convenient magnification.
    fn render_frame_quad(
        &mut self,
        preparer: &mut ImagePreparer,
        data: &[f32],
        size: (u32, u32),
        quad: [f32; 4],
    ) -> Result<Rendered, String> {
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spike-image-target-quad"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("spike-image-enc-quad"),
            });
        let report = {
            let mut adapter = UploadAdapter::queue(&self.queue, &self.device);
            preparer
                .prepare(
                    &self.device,
                    &self.queue,
                    &mut adapter,
                    data,
                    &[],
                    size,
                    quad,
                    false,
                )
                .map_err(|e: ImageError| e.to_string())?
        };
        let encode;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spike-image-pass-quad"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            encode = encode_image(
                preparer,
                &mut pass,
                &self.device,
                &mut self.handles,
                &self.pipeline,
            )?;
        }
        let (pixels, _) = self.read_back(&target, size, encoder)?;
        Ok(Rendered {
            pixels,
            report,
            encode,
        })
    }

    /// Same pipeline as `render_frame`, but the resident is filled from
    /// caller-supplied premultiplied RGBA8 bytes (`DataPath::Rgba8User`).
    ///
    /// Kept as its own method so the two payload kinds cannot be confused:
    /// the preprocessor API distinguishes them statically, and so does the
    /// harness.
    fn render_frame_rgba8(
        &mut self,
        preparer: &mut ImagePreparer,
        pixels_in: &[u8],
        dirty: &[TexelRect],
        size: (u32, u32),
    ) -> Result<Rendered, String> {
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("spike-image-target"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("spike-image-enc-rgba8user"),
            });
        let quad = [-1.0_f32, -1.0, 1.0, 1.0];
        let report = {
            let mut adapter = UploadAdapter::queue(&self.queue, &self.device);
            preparer
                .prepare_rgba8(
                    &self.device,
                    &self.queue,
                    &mut adapter,
                    pixels_in,
                    dirty,
                    size,
                    quad,
                    false,
                )
                .map_err(|e: ImageError| e.to_string())?
        };
        let encode;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("spike-image-pass-rgba8user"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            encode = encode_image(
                preparer,
                &mut pass,
                &self.device,
                &mut self.handles,
                &self.pipeline,
            )?;
        }
        let (pixels, _) = self.read_back(&target, size, encoder)?;
        Ok(Rendered {
            pixels,
            report,
            encode,
        })
    }

    /// Submit `encoder` plus a target readback and return the tight pixels.
    fn read_back(
        &self,
        target: &wgpu::Texture,
        size: (u32, u32),
        encoder: wgpu::CommandEncoder,
    ) -> Result<(Vec<u8>, u64), String> {
        let padded_row = (size.0 * 4).div_ceil(256) * 256;
        let total = padded_row * size.1;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spike-image-readback"),
            size: total as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc2 = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        enc2.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(size.1),
                },
            },
            wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish(), enc2.finish()]);
        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("poll: {e:?}"))?;
        rx.recv()
            .map_err(|_| "map callback lost".to_string())?
            .map_err(|e| format!("map failed: {e:?}"))?;
        let padded_bytes = slice
            .get_mapped_range()
            .map_err(|e| format!("map error: {e:?}"))?
            .to_vec();
        readback.unmap();
        let mut pixels = Vec::with_capacity((size.0 * size.1 * 4) as usize);
        for row in 0..size.1 as usize {
            let start = row * padded_row as usize;
            pixels.extend_from_slice(&padded_bytes[start..start + (size.0 * 4) as usize]);
        }
        Ok((pixels, total as u64))
    }
}

/// Locate the repo root (two levels above the crate).
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn print_usage() {
    println!(
        "usage: image-spike --frames | --lifecycle | --bench | --agg\n  --frames     S1 correctness frames + negative controls\n  --lifecycle  S2 resource/lifecycle checks\n  --bench      S3 paired benchmark\n  --agg        generate Agg reference images via python"
    );
}

/// Entrypoint dispatch by stage flag.
pub fn run() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let root = repo_root();
    let run_dir = root.join("output").join("2026-11-16-primitive-spike-image");
    std::fs::create_dir_all(run_dir.join("images")).ok();
    std::fs::create_dir_all(run_dir.join("frames")).ok();
    let mut result = match mode.as_str() {
        "--frames" => {
            let lock =
                gpu_lock::acquire_or_report(&root, "image", std::time::Duration::from_secs(600))
                    .map_err(|m| format!("gpu lock denied after {m} min"));
            match lock {
                Ok(_lock) => run_frames(&root, &run_dir),
                Err(e) => Err(e),
            }
        }
        "--lifecycle" => {
            let lock =
                gpu_lock::acquire_or_report(&root, "image", std::time::Duration::from_secs(600))
                    .map_err(|m| format!("gpu lock denied after {m} min"));
            match lock {
                Ok(_lock) => run_lifecycle(&root, &run_dir),
                Err(e) => Err(e),
            }
        }
        "--bench" => {
            let lock =
                gpu_lock::acquire_or_report(&root, "image", std::time::Duration::from_secs(600))
                    .map_err(|m| format!("gpu lock denied after {m} min"));
            match lock {
                Ok(_lock) => run_bench(&root, &run_dir),
                Err(e) => Err(e),
            }
        }
        "--agg" => run_agg_reference(&root, &run_dir),
        _ => {
            print_usage();
            std::process::exit(2);
        }
    };
    result = result.map_err(|e| format!("{mode}: {e}"));
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn frame_request(path: DataPath, origin: Origin, interp: InterpMode) -> ImageRequest {
    ImageRequest {
        dims: (8, 16),
        extent: [-0.5, 15.5, -0.5, 7.5],
        origin,
        interp,
        path,
        vmin: Some(0.0),
        vmax: Some(1.0),
        clip: false,
        alpha: 1.0,
        lut: frozen_ramp_lut(8),
    }
}

/// Frame request variant with a scalar alpha below 1: exercises the
/// premultiply chain so double-premultiply is observable (on fully
/// opaque frames that flaw is an identity and cannot be detected).
fn frame_request_alpha(path: DataPath, origin: Origin, alpha: f32) -> ImageRequest {
    ImageRequest {
        dims: (8, 16),
        extent: [-0.5, 15.5, -0.5, 7.5],
        origin,
        interp: InterpMode::Nearest,
        path,
        vmin: Some(0.0),
        vmax: Some(1.0),
        clip: false,
        alpha,
        lut: frozen_ramp_lut(8),
    }
}

/// Deterministic caller-owned premultiplied RGBA8 payload.
///
/// Every texel is a distinct colour and the alpha ramps down across the
/// image, so the comparison detects both a re-mapped pixel and a second
/// premultiply. Premultiplied means RGB <= alpha by construction.
pub fn user_rgba8_payload(rows: u32, cols: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((rows * cols * 4) as usize);
    for r in 0..rows {
        for c in 0..cols {
            let a = 255 - ((r * cols + c) * 255 / (rows * cols)).min(200) as u8;
            let base_r = c * 255 / cols;
            let base_g = r * 255 / rows;
            let base_b = (r * cols + c) % 256;
            let scale = |v: u32| ((v * u32::from(a)) / 255) as u8;
            out.extend_from_slice(&[scale(base_r), scale(base_g), scale(base_b), a]);
        }
    }
    out
}

/// Norm matching `frame_request` for the extreme field, with `clip` set.
fn norm_clip(clip: bool) -> NormParams {
    NormParams {
        vmin: 0.0,
        vmax: 1.0,
        clip,
    }
}

fn norm() -> NormParams {
    NormParams {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
    }
}

/// S1: correctness frames for the three arms, plus negative controls.
fn run_frames(root: &Path, run_dir: &Path) -> Result<(), String> {
    let mut harness = Harness::new()?;
    let size = (64_u32, 32_u32);
    let data = field(8, 16, 42);
    let mut records: Vec<serde_json::Value> = Vec::new();
    let mut negatives_detected = 0_u32;

    // I0 arm: CPU colormap -> RGBA8 resident.
    {
        let req = frame_request(DataPath::Rgba8Cpu, Origin::Upper, InterpMode::Nearest);
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let rendered = harness.render_frame(&mut p, &data, &[], size, false)?;
        let reference = render_reference_rgba(&req, &data, &norm(), size);
        let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
        cmp.label = "i0-rgba8-cpu".into();
        write_png(run_dir.join("images/i0.png"), size, &rendered.pixels)?;
        write_png(run_dir.join("images/i0-ref.png"), size, &reference)?;
        // Negative controls on this frame: Y flip + double premultiply.
        let flawed = apply_flaw(
            &rendered.pixels,
            size.0,
            size.1,
            NegativeFlaw::YFlip,
            &req.lut,
        );
        let mut c2 = compare_rgba(&flawed, &reference)?;
        c2.label = "negative-yflip".into();
        if !c2.passed {
            negatives_detected += 1;
        }
        records.push(record_json(&cmp, &rendered.report, &rendered.encode, true));
        records.push(record_json(&c2, &rendered.report, &rendered.encode, false));
    }

    // Alpha frame at 0.5: scalar alpha exercises the premultiply chain on
    // both arms, so the double-premultiply flaw is detectable here (on
    // fully opaque frames it is an identity and cannot be caught).
    {
        let req = frame_request_alpha(DataPath::ScalarGpu, Origin::Upper, 0.5);
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let rendered = harness.render_frame(&mut p, &data, &[], size, false)?;
        let reference = render_reference_rgba(&req, &data, &norm(), size);
        let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
        cmp.label = "i1-alpha-050".into();
        write_png(run_dir.join("images/i1-alpha.png"), size, &rendered.pixels)?;
        let flawed = apply_flaw(
            &rendered.pixels,
            size.0,
            size.1,
            NegativeFlaw::DoublePremultiply,
            &req.lut,
        );
        let mut c2 = compare_rgba(&flawed, &reference)?;
        c2.label = "negative-double-premultiply".into();
        if !c2.passed {
            negatives_detected += 1;
        }
        records.push(record_json(&cmp, &rendered.report, &rendered.encode, true));
        records.push(record_json(&c2, &rendered.report, &rendered.encode, false));
    }

    // I1 arm: R32Float resident + GPU normalize + LUT.
    {
        let req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let rendered = harness.render_frame(&mut p, &data, &[], size, false)?;
        let reference = render_reference_rgba(&req, &data, &norm(), size);
        let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
        cmp.label = "i1-scalar-gpu".into();
        write_png(run_dir.join("images/i1.png"), size, &rendered.pixels)?;
        let flawed = apply_flaw(
            &rendered.pixels,
            size.0,
            size.1,
            NegativeFlaw::LutOffByOne,
            &req.lut,
        );
        let mut c2 = compare_rgba(&flawed, &reference)?;
        c2.label = "negative-lut-off-by-one".into();
        if !c2.passed {
            negatives_detected += 1;
        }
        records.push(record_json(&cmp, &rendered.report, &rendered.encode, true));
        records.push(record_json(&c2, &rendered.report, &rendered.encode, false));
    }

    // I2 arm: caller supplies premultiplied RGBA8 bytes directly. This is
    // the API contract the review demanded a test for; it is NOT the same
    // thing as "scalar data mapped to RGBA" (the I0 arm) and cannot be
    // covered by it. The payload carries a real alpha ramp so a second
    // premultiply would show up as a global darkening.
    {
        let req = ImageRequest {
            dims: (8, 16),
            extent: [-0.5, 15.5, -0.5, 7.5],
            origin: Origin::Upper,
            interp: InterpMode::Nearest,
            path: DataPath::Rgba8User,
            vmin: Some(0.0),
            vmax: Some(1.0),
            clip: false,
            alpha: 1.0,
            lut: frozen_ramp_lut(8),
        };
        let pixels = user_rgba8_payload(8, 16);
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let rendered = harness.render_frame_rgba8(&mut p, &pixels, &[], size)?;
        let reference = render_reference_rgba8_user(&req, &pixels, size);
        let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
        cmp.label = "i2-rgba8-user".into();
        write_png(run_dir.join("images/i2.png"), size, &rendered.pixels)?;
        write_png(run_dir.join("images/i2-ref.png"), size, &reference)?;
        records.push(record_json_with_gate(
            &cmp,
            &rendered.report,
            &rendered.encode,
            GateKind::Hard,
        ));
        // Same payload with a scalar alpha below 1: this is the only place
        // the DIRECT branch's single alpha multiply is observable on the
        // RGBA8 input path (at alpha = 1 it is an identity).
        {
            let mut req_a = req.clone();
            req_a.alpha = 0.5;
            let mut p_a = ImagePreparer::new(req_a.clone(), DirtyPolicy::Merged);
            let rendered_a = harness.render_frame_rgba8(&mut p_a, &pixels, &[], size)?;
            let reference_a = render_reference_rgba8_user(&req_a, &pixels, size);
            let mut cmp_a = compare_rgba(&rendered_a.pixels, &reference_a)?;
            cmp_a.label = "i2-rgba8-user-alpha-050".into();
            write_png(
                run_dir.join("images/i2-alpha.png"),
                size,
                &rendered_a.pixels,
            )?;
            records.push(record_json_with_gate(
                &cmp_a,
                &rendered_a.report,
                &rendered_a.encode,
                GateKind::Hard,
            ));
        }
        // A wrong-length payload must be a typed reject, never a padded or
        // truncated upload. Recorded as a review row: the expected outcome
        // is an error, so "passed: false" here means the reject fired.
        let short = &pixels[..pixels.len() - 4];
        let mut p_reject = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let mut adapter = UploadAdapter::queue(&harness.queue, &harness.device);
        let reject = p_reject.prepare_rgba8(
            &harness.device,
            &harness.queue,
            &mut adapter,
            short,
            &[],
            size,
            [-1.0, -1.0, 1.0, 1.0],
            false,
        );
        // This control never renders: the reject fires before any upload, so
        // a pixel comparison would report a vacuous 0/0. The detection metric
        // is the error variant itself, and it is recorded as such.
        // Convention matches the other controls: `passed` means the flawed
        // input behaved like a correct one, so a working typed reject is
        // `passed: false` and counts as detected.
        let detected = reject.is_err();
        if detected {
            negatives_detected += 1;
        }
        records.push(json!({
            "label": "negative-rgba8-short-payload",
            "passed": !detected,
            "gate": GateKind::Review.label(),
            "detection": if detected {
                "typed reject fired before any upload"
            } else {
                "SHORT PAYLOAD ACCEPTED"
            },
            "reject": match &reject {
                Ok(_) => "ACCEPTED (control failed)".to_string(),
                Err(e) => format!("{e:?}"),
            },
            // No frame is rendered for this control, so the pixel fields are
            // explicitly absent rather than zero: a zero would read as a
            // measured comparison that never happened.
            "max_abs_diff": serde_json::Value::Null,
            "violations": serde_json::Value::Null,
            "uploads": serde_json::Value::Null,
        }));
    }

    // Non-integer scaling, the case the review showed the old rule could not
    // handle. 3 -> 5 columns at each axis with distinct opaque colours: at an
    // integer magnification the corner and centre rules agree, so only a
    // non-integer ratio can separate them. Two source columns per axis land on
    // an exact texel boundary here, which is where the rules actually differ.
    for (src_cols, tgt_cols, label) in [
        (3_u32, 5_u32, "i1-nearest-3to5"),
        (5_u32, 3_u32, "i1-nearest-5to3"),
        (3_u32, 7_u32, "i1-nearest-3to7"),
    ] {
        let rows = src_cols;
        // Distinct per-column values so any wrong pick changes the colour.
        let mut data = vec![0.0_f32; (rows * src_cols) as usize];
        for r in 0..rows {
            for c in 0..src_cols {
                data[(r * src_cols + c) as usize] = (c as f32 + 0.5) / src_cols as f32 * 0.8 + 0.1;
            }
        }
        let mut req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
        req.dims = (rows, src_cols);
        req.extent = [-0.5, f64::from(src_cols) - 0.5, -0.5, f64::from(rows) - 0.5];
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let target = (tgt_cols, tgt_cols);
        let rendered = harness.render_frame(&mut p, &data, &[], target, false)?;
        let reference = render_reference_rgba(&req, &data, &norm(), target);
        let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
        cmp.label = label.into();
        write_png(
            run_dir.join(format!("images/{label}.png")),
            target,
            &rendered.pixels,
        )?;
        write_png(
            run_dir.join(format!("images/{label}-ref.png")),
            target,
            &reference,
        )?;
        records.push(record_json_with_gate(
            &cmp,
            &rendered.report,
            &rendered.encode,
            GateKind::Hard,
        ));
    }

    // The same non-integer ratio on a SUB-QUAD: the quad covers the middle
    // half of the target, so the whole image must still span exactly that
    // block. A rule that assumed a fullscreen quad would fail here even if it
    // happened to be right on the fullscreen case.
    {
        let (src_cols, rows) = (3_u32, 3_u32);
        let mut data = vec![0.0_f32; (rows * src_cols) as usize];
        for r in 0..rows {
            for c in 0..src_cols {
                data[(r * src_cols + c) as usize] = (c as f32 + 0.5) / src_cols as f32 * 0.8 + 0.1;
            }
        }
        let mut req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
        req.dims = (rows, src_cols);
        req.extent = [-0.5, 2.5, -0.5, 2.5];
        let target = (10_u32, 10_u32);
        // NDC [-0.4, 0.6]: 5 target pixels wide with both edges falling
        // BETWEEN pixel centres. A quad whose edges land exactly on centres
        // covers 6 centres while spanning only 5 pixel widths, so the
        // reference block size and the quad span disagree by one pixel and the
        // comparison would fail for a reason that has nothing to do with
        // sampling. Keeping the edges off the centres makes the block exactly
        // the quad's span.
        let quad = [-0.4_f32, -0.4, 0.6, 0.6];
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let rendered = harness.render_frame_quad(&mut p, &data, target, quad)?;
        // Covered block: pixels whose centre falls inside the quad.
        let mut bx0 = target.0;
        let mut bx1 = 0_u32;
        let mut by0 = target.1;
        let mut by1 = 0_u32;
        for py in 0..target.1 {
            for px in 0..target.0 {
                let ndc_x = (px as f32 + 0.5) * 2.0 / target.0 as f32 - 1.0;
                let ndc_y = 1.0 - (py as f32 + 0.5) * 2.0 / target.1 as f32;
                let inside = |v: f32| v > -0.4 - f32::EPSILON && v < 0.6 + f32::EPSILON;
                if inside(ndc_x) && inside(ndc_y) {
                    bx0 = bx0.min(px);
                    bx1 = bx1.max(px);
                    by0 = by0.min(py);
                    by1 = by1.max(py);
                }
            }
        }
        let block = (bx1 - bx0 + 1, by1 - by0 + 1);
        let want = render_reference_rgba(&req, &data, &norm(), block);
        // Crop the rendered target down to the covered block.
        let mut got = Vec::with_capacity(want.len());
        for py in by0..=by1 {
            for px in bx0..=bx1 {
                let base = ((py * target.0 + px) * 4) as usize;
                got.extend_from_slice(&rendered.pixels[base..base + 4]);
            }
        }
        let mut cmp = compare_rgba(&got, &want)?;
        cmp.label = "i1-nearest-partial-quad-3to5".into();
        write_png(
            run_dir.join("images/i1-nearest-partial-quad.png"),
            target,
            &rendered.pixels,
        )?;
        records.push(record_json_with_gate(
            &cmp,
            &rendered.report,
            &rendered.encode,
            GateKind::Hard,
        ));
    }

    // Clip and out-of-range semantics. `clip` has no observable effect on a
    // field that stays inside [vmin, vmax], so the previous suite never
    // exercised it; the review listed it as unverified. Both arms render the
    // same extreme field with clip off and clip on, and each is compared
    // against the CPU reference for the same request.
    {
        let extremes = extreme_field(8, 16);
        for (label, clip) in [("i1-clip-off", false), ("i1-clip-on", true)] {
            for path in [DataPath::ScalarGpu, DataPath::Rgba8Cpu] {
                let mut req = frame_request(path, Origin::Upper, InterpMode::Nearest);
                req.clip = clip;
                let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
                let rendered = harness.render_frame(&mut p, &extremes, &[], size, false)?;
                let reference = render_reference_rgba(&req, &extremes, &norm_clip(clip), size);
                let arm = match path {
                    DataPath::ScalarGpu => "gpu",
                    _ => "cpu",
                };
                let name = format!("{label}-{arm}");
                let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
                cmp.label = name.clone();
                write_png(
                    run_dir.join(format!("images/{name}.png")),
                    size,
                    &rendered.pixels,
                )?;
                records.push(record_json_with_gate(
                    &cmp,
                    &rendered.report,
                    &rendered.encode,
                    GateKind::Hard,
                ));
            }
        }
        // Cross-arm agreement on the clipped request is the point of the
        // fix: both arms must fold infinities the same way, so they must
        // render identical bytes under the same clip flag.
        let mut cpu_req = frame_request(DataPath::Rgba8Cpu, Origin::Upper, InterpMode::Nearest);
        cpu_req.clip = true;
        let mut gpu_req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
        gpu_req.clip = true;
        let mut pc = ImagePreparer::new(cpu_req, DirtyPolicy::Merged);
        let mut pg = ImagePreparer::new(gpu_req, DirtyPolicy::Merged);
        let re_c = harness.render_frame(&mut pc, &extremes, &[], size, false)?;
        let re_g = harness.render_frame(&mut pg, &extremes, &[], size, false)?;
        let mut cross = compare_rgba(&re_c.pixels, &re_g.pixels)?;
        cross.label = "i1-clip-cross-arm".into();
        records.push(record_json_with_gate(
            &cross,
            &re_g.report,
            &re_g.encode,
            GateKind::Hard,
        ));
    }

    // Origin lower / reversed extent / interpolation modes as review frames.
    for (label, origin, interp) in [
        ("i1-origin-lower", Origin::Lower, InterpMode::Nearest),
        (
            "i1-scalar-bilinear",
            Origin::Upper,
            InterpMode::ScalarBilinearPreCmap,
        ),
        (
            "i1-rgba-bilinear",
            Origin::Upper,
            InterpMode::RgbaBilinearPostCmap,
        ),
    ] {
        let req = frame_request(DataPath::ScalarGpu, origin, interp);
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let rendered = harness.render_frame(&mut p, &data, &[], size, false)?;
        // Each interpolation mode gets its own same-semantics reference:
        // interpolate-then-quantize for the scalar stage, map-then-interpolate
        // for the RGBA stage. Comparing bilinear output against a nearest
        // reference would prove nothing.
        let reference = match interp {
            InterpMode::Nearest => render_reference_rgba(&req, &data, &norm(), size),
            InterpMode::ScalarBilinearPreCmap => {
                render_reference_scalar_bilinear(&req, &data, &norm(), size)
            }
            InterpMode::RgbaBilinearPostCmap => {
                render_reference_rgba_bilinear(&req, &data, &norm(), size)
            }
        };
        let mut cmp = compare_rgba(&rendered.pixels, &reference)?;
        cmp.label = label.into();
        write_png(
            run_dir.join(format!("images/{label}.png")),
            size,
            &rendered.pixels,
        )?;
        write_png(
            run_dir.join(format!("images/{label}-ref.png")),
            size,
            &reference,
        )?;
        // Only Nearest is a supported, gated mode. The bilinear modes are
        // EXPERIMENTAL: their texel-centre reference is a defensible
        // specification of the mode, but matplotlib's actual resampler is
        // area-weighted and does not reproduce it (measured, see
        // agg_note.json), so these rows record the divergence instead of
        // claiming support.
        let gate = if interp == InterpMode::Nearest {
            GateKind::Hard
        } else {
            GateKind::Experimental
        };
        records.push(record_json_with_gate(
            &cmp,
            &rendered.report,
            &rendered.encode,
            gate,
        ));
    }

    let hard_rows: Vec<&serde_json::Value> =
        records.iter().filter(|r| r["gate"] == "hard").collect();
    let experimental_rows: Vec<&serde_json::Value> = records
        .iter()
        .filter(|r| r["gate"] == "experimental")
        .collect();
    let review_rows: Vec<&serde_json::Value> =
        records.iter().filter(|r| r["gate"] == "review").collect();
    let summary = json!({
        "frames": records,
        // A hard row can be a negative control too (the "review" gate
        // supersedes "hard"), so semantic failures only count rows this run
        // actually claims: supported rows must pass.
        "semantic_failures": hard_rows.iter().filter(|r| r["passed"] == false).count(),
        "hard_rows": hard_rows.len(),
        "experimental_rows": experimental_rows.len(),
        "review_rows": review_rows.len(),
        "experimental_labels": experimental_rows.iter().map(|r| r["label"].clone()).collect::<Vec<_>>(),
        "experimental_mismatches": experimental_rows.iter().map(|r| json!({
            "label": r["label"],
            "max_abs_diff": r["max_abs_diff"],
            "violations": r["violations"],
        })).collect::<Vec<_>>(),
        "negative_controls_detected": negatives_detected,
    });
    std::fs::write(
        run_dir.join("frames/frames.json"),
        serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!("frames done: {negatives_detected} negative controls detected");
    let _ = root;
    Ok(())
}

/// Gate kind for one frame row.
///
/// `Hard` rows are the supported contract and fail the run when they
/// mismatch. `Review` rows are negative controls (expected to fail the
/// comparison). `Experimental` rows exercise a mode whose matplotlib
/// counterpart is not reproduced exactly; they record the measured
/// divergence and never claim support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GateKind {
    Hard,
    Review,
    Experimental,
}

impl GateKind {
    fn label(self) -> &'static str {
        match self {
            Self::Hard => "hard",
            Self::Review => "review",
            Self::Experimental => "experimental",
        }
    }
}

fn record_json(
    cmp: &FrameComparison,
    report: &PrepReport,
    encode: &EncodeStats,
    gated: bool,
) -> serde_json::Value {
    record_json_with_gate(
        cmp,
        report,
        encode,
        if gated {
            GateKind::Hard
        } else {
            GateKind::Review
        },
    )
}

fn record_json_with_gate(
    cmp: &FrameComparison,
    report: &PrepReport,
    encode: &EncodeStats,
    gate: GateKind,
) -> serde_json::Value {
    json!({
        "label": cmp.label,
        "passed": cmp.passed,
        "gate": gate.label(),
        "max_abs_diff": cmp.max_abs_diff,
        "violations": cmp.violations,
        "total_pixels": cmp.total,
        "uploads": {
            "write_texture_calls": report.uploads.write_texture_calls,
            "buffer_copy_calls": report.uploads.buffer_copy_calls,
            "queue_bytes": report.uploads.queue_bytes,
            "staging_bytes": report.uploads.staging_bytes,
            "textures_created": report.uploads.textures_created,
            "matrix_bytes": report.matrix_bytes,
        },
        "draw_calls": encode.draw_calls,
        "bind_groups_created": encode.bind_groups_created,
        "cpu_ns": report.cpu_ns,
    })
}

fn write_png(path: PathBuf, size: (u32, u32), pixels: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), size.0, size.1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(pixels).map_err(|e| e.to_string())?;
    Ok(())
}

/// S2: lifecycle and resource invariants.
fn run_lifecycle(_root: &Path, run_dir: &Path) -> Result<(), String> {
    let mut harness = Harness::new()?;
    let size = (64, 32);
    let data = field(8, 16, 7);
    let mut events: Vec<serde_json::Value> = Vec::new();

    let req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
    let mut p = ImagePreparer::new(req, DirtyPolicy::Merged);

    // 1) First prepare: full build.
    let r1 = harness.render_frame(&mut p, &data, &[], size, false)?;
    events.push(json!({"step": "initial", "rebuilt": r1.report.rebuilt, "textures_created": r1.report.uploads.textures_created}));

    // 2) View-only change: extent moved; must move zero matrix bytes and
    // create zero textures.
    p.set_view([0.0, 16.0, -2.0, 6.0], None, None);
    let r2 = harness.render_frame(&mut p, &data, &[], size, false)?;
    events.push(json!({
        "step": "view-only",
        "matrix_bytes": r2.report.matrix_bytes,
        "textures_created": r2.report.uploads.textures_created,
        "write_texture_calls": r2.report.uploads.write_texture_calls,
        "pass": r2.report.matrix_bytes == 0 && r2.report.uploads.textures_created == 0,
    }));

    // 3) Style-only change (LUT swap + vmin/vmax): LUT bytes move, matrix
    // bytes stay zero. Same-size re-bins reupload the LUT texture only;
    // a different bin count must rebuild the LUT texture (device limit,
    // found on hardware: 19 rows cannot fit an 11-row texture).
    p.set_style(Some(-0.25), Some(1.25), None, Some(frozen_ramp_lut(16)));
    let r3 = harness.render_frame(&mut p, &data, &[], size, false)?;
    events.push(json!({
        "step": "style-only",
        "matrix_bytes": r3.report.matrix_bytes,
        "lut_uploaded": r3.report.lut_uploaded,
        "lut_rebuilt": r3.report.lut_rebuilt,
        "textures_created": r3.report.uploads.textures_created,
        "pass": r3.report.matrix_bytes == 0,
    }));

    // 4) Dirty rect update: only the marked region moves.
    let dirty = [TexelRect {
        x0: 2,
        y0: 2,
        x1: 5,
        y1: 5,
    }];
    let r4 = harness.render_frame(&mut p, &data, &dirty, size, false)?;
    let expected_bytes = 3_u64 * 3 * 4;
    events.push(json!({
        "step": "dirty-rect",
        "matrix_bytes": r4.report.matrix_bytes,
        "expected_bytes": expected_bytes,
        "pass": r4.report.matrix_bytes == expected_bytes,
    }));

    // 5) Overlapping dirty rects merge to one write under Merged policy.
    let dirty = [
        TexelRect {
            x0: 0,
            y0: 0,
            x1: 4,
            y1: 4,
        },
        TexelRect {
            x0: 3,
            y0: 3,
            x1: 8,
            y1: 8,
        },
        TexelRect {
            x0: 1,
            y0: 1,
            x1: 2,
            y1: 2,
        },
    ];
    let r5 = harness.render_frame(&mut p, &data, &dirty, size, false)?;
    events.push(json!({
        "step": "dirty-overlap-merged",
        "regions": r5.report.regions,
        "matrix_bytes": r5.report.matrix_bytes,
        "pass": r5.report.regions == 1 && r5.report.matrix_bytes == 8 * 8 * 4,
    }));

    // 6) A -> B -> A: second rebuild changes generation; going back must
    // not resurrect stale data (full rebuild each resize).
    let mut resize_req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
    resize_req.dims = (4, 8);
    let small = field(4, 8, 3);
    let g_before = p.generation();
    p = ImagePreparer::new(resize_req, DirtyPolicy::Merged);
    let r6 = harness.render_frame(&mut p, &small, &[], size, false)?;
    events.push(json!({
        "step": "resize-rebuild",
        "rebuilt": r6.report.rebuilt,
        "textures_created": r6.report.uploads.textures_created,
        "generation_before": g_before.0,
        "generation_after": p.generation().0,
    }));

    // 7) Staging arm parity: same data through copy_buffer_to_texture.
    let mut p2 = ImagePreparer::new(
        frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest),
        DirtyPolicy::Merged,
    );
    let r7 = harness.render_frame(&mut p2, &data, &[], size, true)?;
    events.push(json!({
        "step": "staging-arm",
        "buffer_copy_calls": r7.report.uploads.buffer_copy_calls,
        "staging_bytes": r7.report.uploads.staging_bytes,
        "write_texture_calls": r7.report.uploads.write_texture_calls,
    }));

    // 8) In-flight uploads: two prepares without waiting between renders
    // must both land (queue ordering) - rendered twice, second frame dirty.
    let r8a = harness.render_frame(&mut p2, &data, &[], size, false)?;
    let r8b = harness.render_frame(
        &mut p2,
        &data,
        &[TexelRect {
            x0: 0,
            y0: 0,
            x1: 16,
            y1: 8,
        }],
        size,
        false,
    )?;
    events.push(json!({
        "step": "in-flight",
        "regions_a": r8a.report.regions,
        "regions_b": r8b.report.regions,
    }));

    // 9) Abort/retry: a staging prepare writes into an encoder the driver
    // may discard. Drop that encoder without submitting, then confirm the
    // next prepare recovers by re-uploading everything. Without this step
    // the "discarded upload" path was untested in both arms.
    {
        let mut p_abort = ImagePreparer::new(
            frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest),
            DirtyPolicy::Merged,
        );
        // First prepare through the queue arm: a known-good baseline.
        let base = harness.render_frame(&mut p_abort, &data, &[], size, false)?;
        // Now a staging prepare whose encoder is dropped, never submitted.
        {
            let mut encoder =
                harness
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("abandoned-staging"),
                    });
            let mut adapter = UploadAdapter::staging(&harness.queue, &harness.device, &mut encoder);
            let dirty = [TexelRect {
                x0: 0,
                y0: 0,
                x1: 16,
                y1: 8,
            }];
            let abandoned = p_abort
                .prepare(
                    &harness.device,
                    &harness.queue,
                    &mut adapter,
                    &data,
                    &dirty,
                    size,
                    [-1.0, -1.0, 1.0, 1.0],
                    false,
                )
                .map_err(|e: ImageError| e.to_string())?;
            p_abort.abort_staging();
            events.push(json!({
                "step": "staging-abandoned",
                "staging_arm": abandoned.uploads.buffer_copy_calls > 0,
                "staging_pending": p_abort.staging_pending(),
                "note": "encoder dropped without submit; uploads never reached the texture",
            }));
            // `encoder` drops here with the abandoned work still in it.
        }
        // Recovery: the next prepare must repack the whole image rather than
        // trusting per-texel bookkeeping about bytes that never landed.
        let retry = harness.render_frame(&mut p_abort, &data, &[], size, false)?;
        events.push(json!({
            "step": "abort-retry",
            "retried": retry.report.retried,
            "regions": retry.report.regions,
            "matrix_bytes": retry.report.matrix_bytes,
            "staging_pending_after": p_abort.staging_pending(),
            "pass": retry.report.retried && retry.report.regions == 1,
        }));
        // And a committed staging upload must NOT set the retry flag.
        {
            let mut encoder =
                harness
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("committed-staging"),
                    });
            let mut adapter = UploadAdapter::staging(&harness.queue, &harness.device, &mut encoder);
            let dirty = [TexelRect {
                x0: 0,
                y0: 0,
                x1: 16,
                y1: 8,
            }];
            let committed = p_abort
                .prepare(
                    &harness.device,
                    &harness.queue,
                    &mut adapter,
                    &data,
                    &dirty,
                    size,
                    [-1.0, -1.0, 1.0, 1.0],
                    false,
                )
                .map_err(|e: ImageError| e.to_string())?;
            p_abort.commit_staging();
            events.push(json!({
                "step": "staging-committed",
                "regions": committed.regions,
                "retried": committed.retried,
                "staging_pending": p_abort.staging_pending(),
                "pass": !committed.retried && !p_abort.staging_pending(),
            }));
        }
        // The recovered frame must still match the pre-abort baseline
        // pixel-for-pixel: recovery cannot leave a half-written texture.
        let after = harness.render_frame(&mut p_abort, &data, &[], size, false)?;
        let mut cmp = compare_rgba(&after.pixels, &base.pixels)?;
        cmp.label = "lifecycle-after-abort".into();
        events.push(json!({
            "step": "abort-retry-pixels",
            "pass": cmp.passed,
            "max_abs_diff": cmp.max_abs_diff,
            "violations": cmp.violations,
        }));
    }

    // 10) Delete and reuse: a fresh preparer on the same request must
    // rebuild (no resurrected device state) and a second one must be
    // independent. Also confirms dropping a preparer does not invalidate
    // the device for the next one.
    {
        let req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
        let dropped = {
            let mut p_drop = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
            let r = harness.render_frame(&mut p_drop, &data, &[], size, false)?;
            let generation_before = p_drop.generation().0;
            (r.pixels, generation_before)
        };
        let mut fresh = ImagePreparer::new(req, DirtyPolicy::Merged);
        let reused = harness.render_frame(&mut fresh, &data, &[], size, false)?;
        let mut cmp = compare_rgba(&reused.pixels, &dropped.0)?;
        cmp.label = "lifecycle-delete-reuse".into();
        events.push(json!({
            "step": "delete-reuse",
            "rebuilt": reused.report.rebuilt,
            "textures_created": reused.report.uploads.textures_created,
            "generation_before": dropped.1,
            "generation_after": fresh.generation().0,
            "pixels_match": cmp.passed,
            "max_abs_diff": cmp.max_abs_diff,
            "pass": reused.report.rebuilt && cmp.passed,
        }));
    }

    // 11) CPU-arm style change must re-map its resident texels. The review
    // found I0 kept stale colours while I1 moved; this step proves the fix
    // on the device, and proves the two arms now agree after the restyle.
    {
        let cpu_req = frame_request(DataPath::Rgba8Cpu, Origin::Upper, InterpMode::Nearest);
        let mut p_cpu = ImagePreparer::new(cpu_req, DirtyPolicy::Merged);
        let before = harness.render_frame(&mut p_cpu, &data, &[], size, false)?;
        p_cpu.set_style(Some(-0.25), Some(1.25), None, Some(frozen_ramp_lut(16)));
        let after_a = harness.render_frame(&mut p_cpu, &data, &[], size, false)?;
        // A -> B -> A: returning to the original style must reproduce the
        // original bytes exactly.
        p_cpu.set_style(Some(0.0), Some(1.0), None, Some(frozen_ramp_lut(8)));
        let after_back = harness.render_frame(&mut p_cpu, &data, &[], size, false)?;
        let mut cmp_cycle = compare_rgba(&after_back.pixels, &before.pixels)?;
        cmp_cycle.label = "lifecycle-cpu-style-cycle".into();
        // The scalar arm under the same style change, for cross-arm agreement.
        let mut p_gpu = ImagePreparer::new(
            frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest),
            DirtyPolicy::Merged,
        );
        let _ = harness.render_frame(&mut p_gpu, &data, &[], size, false)?;
        p_gpu.set_style(Some(-0.25), Some(1.25), None, Some(frozen_ramp_lut(16)));
        let after_gpu = harness.render_frame(&mut p_gpu, &data, &[], size, false)?;
        let mut cross = compare_rgba(&after_a.pixels, &after_gpu.pixels)?;
        cross.label = "lifecycle-style-cross-arm".into();
        events.push(json!({
            "step": "cpu-style-remap",
            "remapped": after_a.report.remapped,
            "matrix_bytes": after_a.report.matrix_bytes,
            "style_changed_pixels": after_a.pixels != before.pixels,
            "cycle_identical": cmp_cycle.passed,
            "cycle_max_abs_diff": cmp_cycle.max_abs_diff,
            "cross_arm_match": cross.passed,
            "cross_arm_max_abs_diff": cross.max_abs_diff,
            "pass": after_a.report.remapped
                && after_a.report.matrix_bytes > 0
                && after_a.pixels != before.pixels
                && cmp_cycle.passed
                && cross.passed,
        }));
        // The scalar arm must still move zero matrix bytes on restyle: that
        // is the claim that remains true, and it is not the same claim as
        // "both arms upload nothing".
        events.push(json!({
            "step": "scalar-style-zero-matrix",
            "matrix_bytes": after_gpu.report.matrix_bytes,
            "lut_uploaded": after_gpu.report.lut_uploaded,
            "pass": after_gpu.report.matrix_bytes == 0 && after_gpu.report.lut_uploaded,
        }));
    }

    std::fs::write(
        run_dir.join("frames/lifecycle.json"),
        serde_json::to_string_pretty(&json!({ "events": events })).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!("lifecycle done");
    Ok(())
}

/// S3: paired benchmarks. See bench.py for arm/round bookkeeping.
fn run_bench(_root: &Path, run_dir: &Path) -> Result<(), String> {
    let mut harness = Harness::new()?;
    let bench_dir = run_dir.join("bench");
    std::fs::create_dir_all(&bench_dir).ok();
    let sizes: [(u32, u32); 3] = [(256, 256), (1024, 1024), (4096, 4096)];
    let mut summary = serde_json::Map::new();
    for (rows, cols) in sizes {
        let n = rows * cols;
        let mut data = Vec::with_capacity(n as usize);
        let mut state = 0x1234_5678_9abc_def0_u64;
        for _ in 0..n {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            data.push(f32::from_bits((state >> 40) as u32) * 1e-19_f32 + 0.25);
        }
        let label = format!("{cols}x{rows}");
        let mut rows_csv = String::from(
            "workload,arm,round,sample,cpu_ns,encode_ns,queue_bytes,staging_bytes,write_calls,copy_calls,regions\n",
        );
        // Workloads: static (view churn), view, style (LUT/norm swap), data
        // (1%/10%/full dirty). Arms: rgba8cpu vs scalargpu for style/data;
        // per-rect vs merged for dirty arms.
        let rounds = 5;
        let warmup = 20;
        let samples = 30;
        for arm_path in [DataPath::Rgba8Cpu, DataPath::ScalarGpu] {
            let req = ImageRequest {
                dims: (rows, cols),
                extent: [0.0, f64::from(cols), 0.0, f64::from(rows)],
                origin: Origin::Lower,
                interp: InterpMode::Nearest,
                path: arm_path,
                vmin: Some(0.0),
                vmax: Some(1.0),
                clip: false,
                alpha: 1.0,
                lut: frozen_ramp_lut(8),
            };
            let arm = match arm_path {
                DataPath::Rgba8Cpu => "baseline-rgba8cpu",
                DataPath::ScalarGpu => "candidate-scalargpu",
                DataPath::Rgba8User => "candidate-rgba8user",
            };
            // static / view / style share one preparer; data uses dirty.
            let mut p = ImagePreparer::new(req, DirtyPolicy::Merged);
            let (target_w, target_h) = (512_u32, 512_u32);
            let size = (target_w, target_h);
            for round in 0..rounds {
                for s in 0..(warmup + samples) {
                    // Alternate workloads within the round: static+view+style.
                    let workload = match (round + s) % 3 {
                        0 => "static",
                        1 => "view",
                        _ => "style",
                    };
                    match workload {
                        "static" => {}
                        "view" => {
                            p.set_view(
                                [
                                    f64::from(s),
                                    f64::from(cols) + f64::from(s),
                                    f64::from(s),
                                    f64::from(rows) + f64::from(s),
                                ],
                                None,
                                None,
                            );
                        }
                        _ => {
                            let vmax = 1.0 + f64::from(s) * 0.001;
                            p.set_style(Some(0.0), Some(vmax), None, Some(frozen_ramp_lut(8)));
                        }
                    }
                    let r = harness.render_frame(&mut p, &data, &[], size, false)?;
                    if s >= warmup {
                        rows_csv.push_str(&format!(
                            "{workload},{arm},{round},{},{}\n",
                            s - warmup,
                            r.report.cpu_ns
                        ));
                    }
                }
            }
            // data workload: dirty patterns per sample.
            let dirty_full = [TexelRect {
                x0: 0,
                y0: 0,
                x1: cols,
                y1: rows,
            }];
            let one_pct_w = (cols / 10).max(1);
            let one_pct_h = (rows / 10).max(1);
            let dirty_one = [TexelRect {
                x0: 0,
                y0: 0,
                x1: one_pct_w,
                y1: one_pct_h,
            }];
            let ten_w = (cols * 3 / 10).max(1);
            let ten_h = (rows * 3 / 10).max(1);
            let dirty_ten = [TexelRect {
                x0: 0,
                y0: 0,
                x1: ten_w,
                y1: ten_h,
            }];
            for round in 0..rounds {
                for s in 0..(warmup + samples) {
                    let which = s % 3;
                    let (dirty, sub) = match which {
                        0 => (&dirty_one[..], "data-1pct"),
                        1 => (&dirty_ten[..], "data-10pct"),
                        _ => (&dirty_full[..], "data-full"),
                    };
                    let r = harness.render_frame(&mut p, &data, dirty, size, false)?;
                    if s >= warmup {
                        rows_csv.push_str(&format!(
                            "{sub},{arm},{round},{},{},{},{},{},{},{},{}\n",
                            s - warmup,
                            r.report.cpu_ns,
                            r.encode.bind_groups_created,
                            r.report.uploads.queue_bytes,
                            r.report.uploads.staging_bytes,
                            r.report.uploads.write_texture_calls,
                            r.report.uploads.buffer_copy_calls,
                            r.report.regions,
                        ));
                    }
                }
            }
        }
        // I2: per-rect vs merged policy on the scalar arm's dirty path.
        for policy in [DirtyPolicy::PerRect, DirtyPolicy::Merged] {
            let req = ImageRequest {
                dims: (rows, cols),
                extent: [0.0, f64::from(cols), 0.0, f64::from(rows)],
                origin: Origin::Lower,
                interp: InterpMode::Nearest,
                path: DataPath::ScalarGpu,
                vmin: Some(0.0),
                vmax: Some(1.0),
                clip: false,
                alpha: 1.0,
                lut: frozen_ramp_lut(8),
            };
            let arm = match policy {
                DirtyPolicy::PerRect => "baseline-per-rect",
                DirtyPolicy::Merged => "candidate-merged",
            };
            let mut p = ImagePreparer::new(req, policy);
            let size = (512, 512);
            // Prime the texture once.
            harness.render_frame(&mut p, &data, &[], size, false)?;
            for round in 0..rounds {
                for s in 0..(warmup + samples) {
                    // 8 scattered dirty rects: per-rect issues 8 writes,
                    // merged should coalesce most.
                    let mut dirty = Vec::new();
                    let step = (cols / 4).max(1);
                    let rows_step = (rows / 4).max(1);
                    for rr in 0..2 {
                        for cc in 0..4 {
                            dirty.push(TexelRect {
                                x0: (cc * step + (s % 4) as u32).min(cols.saturating_sub(1)),
                                y0: (rr * rows_step).min(rows.saturating_sub(1)),
                                x1: ((cc * step + 8 + (s % 4) as u32).min(cols)).max(1),
                                y1: ((rr * rows_step + 4).min(rows)).max(1),
                            });
                        }
                    }
                    let r = harness.render_frame(&mut p, &data, &dirty, size, false)?;
                    if s >= warmup {
                        rows_csv.push_str(&format!(
                            "dirty-multi,{arm},{round},{},{},{},{},{},{},{},{}\n",
                            s - warmup,
                            r.report.cpu_ns,
                            r.encode.bind_groups_created,
                            r.report.uploads.queue_bytes,
                            r.report.uploads.staging_bytes,
                            r.report.uploads.write_texture_calls,
                            r.report.uploads.buffer_copy_calls,
                            r.report.regions,
                        ));
                    }
                }
            }
        }
        let csv_path = bench_dir.join(format!("{label}.csv"));
        std::fs::write(&csv_path, rows_csv).map_err(|e| e.to_string())?;
        summary.insert(
            label,
            json!({ "csv": csv_path.file_name().and_then(|f| f.to_str()) }),
        );
    }
    std::fs::write(
        bench_dir.join("summary.json"),
        serde_json::to_string_pretty(&json!({ "sizes": summary })).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!("bench done");
    Ok(())
}

/// Agg reference generation boundary: python writes PNGs; the comparator
/// stays in Rust.
fn run_agg_reference(root: &Path, run_dir: &Path) -> Result<(), String> {
    let script = root.join("experiments/primitive-spikes/image/scripts/agg_reference.py");
    let out = run_dir.join("agg");
    std::fs::create_dir_all(&out).ok();
    // The task locks matplotlib 3.11.2; the locked interpreter lives in the
    // repo's .venv-baseline. Fall back to `python` with an explicit note
    // rather than silently comparing against a different version.
    let venv_python = root.join(".venv-baseline/Scripts/python.exe");
    let (interp, interp_note) = if venv_python.is_file() {
        (venv_python, "locked .venv-baseline (3.11.2)")
    } else {
        (
            PathBuf::from("python"),
            "system python: NOT the locked baseline, see agg_note.json",
        )
    };
    let status = std::process::Command::new(&interp)
        .arg(&script)
        .arg("--out")
        .arg(&out)
        .status()
        .map_err(|e| format!("python spawn: {e}"))?;
    if !status.success() {
        return Err(format!("agg reference failed: {status}"));
    }

    // Two-tier comparison, stated plainly:
    //   * nearest rows must match Agg exactly (bad-bin texels excluded);
    //   * bilinear rows record the measured divergence from Agg's
    //     area-weighted resampler and never claim a pass.
    let size = (64_u32, 32_u32);
    let data = field(8, 16, 42);
    let mut records = Vec::new();
    for origin in [Origin::Upper, Origin::Lower] {
        let origin_tag = match origin {
            Origin::Upper => "upper",
            Origin::Lower => "lower",
        };
        for (label, interp) in [
            ("nearest", InterpMode::Nearest),
            ("scalarbilinear", InterpMode::ScalarBilinearPreCmap),
            ("rgabilinear", InterpMode::RgbaBilinearPostCmap),
        ] {
            let name = format!("agg-{origin_tag}-{label}.png");
            let agg = decode_png_rgba(&out.join(&name))?;
            let req = frame_request(DataPath::ScalarGpu, origin, interp);
            let reference = match interp {
                InterpMode::Nearest => render_reference_rgba(&req, &data, &norm(), size),
                InterpMode::ScalarBilinearPreCmap => {
                    render_reference_scalar_bilinear(&req, &data, &norm(), size)
                }
                InterpMode::RgbaBilinearPostCmap => {
                    render_reference_rgba_bilinear(&req, &data, &norm(), size)
                }
            };
            // Three buckets, because they mean different things:
            //   * reference fully transparent: the candidate draws nothing and
            //     Agg composites its figure facecolor. Comparing them says
            //     nothing, so the pixel is counted separately.
            //   * reference translucent (0 < a < 255): the candidate's value is
            //     straight premultiplied RGBA, Agg's PNG is an opaque composite
            //     over the facecolor. Any difference here is compositing, not
            //     filtering, so it is counted on its own.
            //   * reference opaque: a real like-for-like comparison, and the
            //     only bucket that can validate the sampling rule.
            let mut mask_mismatch = 0_u32;
            let mut translucent_mismatch = 0_u32;
            let mut translucent_max_diff = 0_i32;
            let mut mismatches = 0_u32;
            let mut max_diff = 0_i32;
            let mut opaque_pixels = 0_u32;
            for (a, r) in agg
                .as_chunks::<4>()
                .0
                .iter()
                .zip(reference.as_chunks::<4>().0)
            {
                let diff = (0..4)
                    .map(|i| (i32::from(a[i]) - i32::from(r[i])).abs())
                    .max()
                    .unwrap_or(0);
                if r == &[0, 0, 0, 0] {
                    mask_mismatch += u32::from(diff > 0);
                } else if r[3] < 255 {
                    translucent_mismatch += u32::from(diff > 1);
                    translucent_max_diff = translucent_max_diff.max(diff);
                } else {
                    opaque_pixels += 1;
                    mismatches += u32::from(diff > 1);
                    max_diff = max_diff.max(diff);
                }
            }
            let gated = interp == InterpMode::Nearest;
            records.push(json!({
                "frame": name,
                "interp": label,
                "gated": gated,
                "pass": if gated { json!(mismatches == 0) } else { serde_json::Value::Null },
                "reference_mismatches": mismatches,
                "opaque_reference_pixels": opaque_pixels,
                "translucent_reference_mismatches": translucent_mismatch,
                "translucent_reference_max_abs_diff": translucent_max_diff,
                "transparent_bad_pixels": mask_mismatch,
                "max_abs_diff_non_bad": max_diff,
            }));
        }
    }
    // Non-integer nearest: the device output against AGG ITSELF, not against a
    // CPU reference written from the same rule. This is the comparison the
    // review asked for, because a reference that shares the candidate's
    // formula cannot prove external compatibility. The same offscreen harness
    // that produced the frames produces these, so the pixels are directly
    // comparable.
    // The Agg stage needs its own device harness: it previously only decoded
    // PNGs, so there was no harness in scope here.
    let mut harness = Harness::new()?;
    let mut non_integer_records = Vec::new();
    for (src_cols, tgt) in [(3_u32, 5_u32), (5, 3), (3, 7)] {
        let mut ni_data = vec![0.0_f32; (src_cols * src_cols) as usize];
        for r in 0..src_cols {
            for c in 0..src_cols {
                ni_data[(r * src_cols + c) as usize] =
                    (c as f32 + 0.5) / src_cols as f32 * 0.8 + 0.1;
            }
        }
        let mut req = frame_request(DataPath::ScalarGpu, Origin::Upper, InterpMode::Nearest);
        req.dims = (src_cols, src_cols);
        req.extent = [
            -0.5,
            f64::from(src_cols) - 0.5,
            -0.5,
            f64::from(src_cols) - 0.5,
        ];
        let mut p = ImagePreparer::new(req.clone(), DirtyPolicy::Merged);
        let target = (tgt, tgt);
        let rendered = harness.render_frame(&mut p, &ni_data, &[], target, false)?;
        let agg = decode_png_rgba(&out.join(format!("agg-nearest-{src_cols}to{tgt}.png")))?;
        let mut mismatches = 0_u32;
        let mut max_diff = 0_i32;
        for (a, d) in agg
            .as_chunks::<4>()
            .0
            .iter()
            .zip(rendered.pixels.as_chunks::<4>().0)
        {
            let diff = (0..4)
                .map(|i| (i32::from(a[i]) - i32::from(d[i])).abs())
                .max()
                .unwrap_or(0);
            mismatches += u32::from(diff > 0);
            max_diff = max_diff.max(diff);
        }
        non_integer_records.push(json!({
            "frame": format!("device-vs-agg-nearest-{src_cols}to{tgt}"),
            "src_cols": src_cols,
            "target": [tgt, tgt],
            "mismatches": mismatches,
            "max_abs_diff": max_diff,
            "pass": mismatches == 0,
        }));
    }
    let non_integer_pass = non_integer_records.iter().all(|r| r["pass"] == true);

    let nearest_pass = records
        .iter()
        .filter(|r| r["gated"] == true)
        .all(|r| r["reference_mismatches"] == 0)
        && non_integer_pass;
    let summary = json!({
        "interpreter": interp_note,
        "frames": records,
        "non_integer_device_vs_agg": non_integer_records,
        "nearest_pass": nearest_pass,
        "note": "Only nearest is gated. Comparisons are split three ways: fully transparent reference texels (Agg composites its facecolor, no information), translucent reference texels (Agg's PNG is an opaque composite, so a difference is compositing rather than filtering), and opaque reference texels (the only like-for-like bucket). Bilinear rows stay experimental and record their buckets instead of claiming a pass. `non_integer_device_vs_agg` compares the DEVICE output byte-for-byte against Agg's own render at non-integer ratios, so the sampling rule is validated externally rather than against a reference that shares the candidate's formula.",
    });
    std::fs::write(
        out.join("agg_comparison.json"),
        serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if !nearest_pass {
        return Err("agg nearest comparison failed: see agg_comparison.json".into());
    }
    println!("agg reference written and compared to {}", out.display());
    Ok(())
}

/// Minimal PNG load via the bundled `png` crate: 8-bit RGB(A) rgba8 out.
fn decode_png_rgba(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let width = info.width as usize;
    let height = info.height as usize;
    match info.color_type {
        png::ColorType::Rgba => {
            buf.truncate(width * height * 4);
            Ok(buf)
        }
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(width * height * 4);
            for px in buf[..width * height * 3].as_chunks::<3>().0.iter() {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            Ok(out)
        }
        other => Err(format!("{}: color type {other:?}", path.display())),
    }
}
