//! Pipeline creation and the params encoding shared by both arms.
//!
//! The pipeline is created once per (device, sample-count) and reused; it
//! has no per-image state. Every per-image fact lives in the 64-byte
//! params buffer, which is the only thing a view/extent/origin/style
//! change rewrites.

use serde::{Deserialize, Serialize};

use super::request::{DataPath, ImageRequest, InterpMode, Origin};

/// Shader-visible params, 64 bytes, written verbatim into the uniform.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ShaderParams {
    /// Physical pixel rect `(x0, y0, x1, y1)` of the quad in NDC space
    /// after the driver's conversion; the vertex stage emits it directly.
    pub screen_quad: [f32; 4],
    /// `data_scale = (sx, sy, tx, ty)` mapping NDC `[-1..1]` onto texel
    /// space `[0..cols] x [0..rows]`, flip- and origin-adjusted.
    pub data_scale: [f32; 4],
    /// `(vmin, inv_range, clip_flag, alpha)`; `inv_range == 0` means the
    /// degenerate `vmin == vmax` case mapping everything to bin 0.
    pub norm: [f32; 4],
    /// `(bins, texel_mode, cols, rows)`; `cols`/`rows` feed the shader's
    /// texel clamping so quad-edge pixels stay in-bounds.
    pub bins_mode: [u32; 4],
}

/// Which textureLoad-based mode the shader uses this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexelMode {
    /// Nearest texel (scalar arm).
    Nearest,
    /// Manual four-tap scalar lerp, stage `data`.
    ScalarLerp,
    /// Colormap-then-lerp on premultiplied RGBA, stage `rgba`.
    RgbaLerp,
    /// CPU arm: resident texels are final premultiplied RGBA8; pick and
    /// emit directly, applying scalar alpha exactly once.
    Direct,
}

impl TexelMode {
    /// Map a request to the shader's texel mode for the resident path.
    ///
    /// Both RGBA-resident paths take `Direct`: their texels are already final
    /// premultiplied colours, so running the normalize + LUT chain over them
    /// would map colours a second time. The difference between the two paths
    /// is who produced those bytes (`pack_region` maps scalars,
    /// `pack_region_rgba8` copies caller bytes), not how they are drawn.
    pub fn of(req: &ImageRequest) -> Self {
        if req.path == DataPath::Rgba8Cpu || req.path == DataPath::Rgba8User {
            return Self::Direct;
        }
        match req.interp {
            InterpMode::Nearest => Self::Nearest,
            InterpMode::ScalarBilinearPreCmap => Self::ScalarLerp,
            InterpMode::RgbaBilinearPostCmap => Self::RgbaLerp,
        }
    }
    /// Integer tag stored in the uniform.
    pub fn tag(self) -> u32 {
        match self {
            Self::Nearest => 0,
            Self::ScalarLerp => 1,
            Self::RgbaLerp => 2,
            Self::Direct => 3,
        }
    }
}

/// Compute the params for one frame of an image at a target.
///
/// `screen_quad` is the NDC rect the quad covers; `target_size` is the
/// physical pixel size the driver renders into. Both come from the driving
/// frame layout; the spike's driver uses a full-viewport quad per image.
///
/// The mapping preserves matplotlib pixel-center semantics: texel `i`
/// center sits at pixel `i + 0.5` in texel space, and the extent's ordered
/// bounds map onto `[0, cols]`/`[0, rows]` exactly, so `origin = Upper`
/// flips the y axis at the `data_scale` level rather than by re-uploading
/// rows.
/// Mapping contract: the vertex stage interpolates NDC at pixel centres and
/// `data_scale` maps NDC onto the texel-centre coordinate
/// `v = (px + 0.5) * cols / tcols - 0.5`. Each mode then applies its own
/// pick rule to `v` (see the derivation below). `origin = Upper` negates the
/// y scale; a reversed extent mirrors the coordinate about `(cols - 1) / 2`.
pub fn build_params(
    req: &ImageRequest,
    target_size: (u32, u32),
    quad_ndc: [f32; 4],
    vmin: f64,
    vmax: f64,
) -> ShaderParams {
    let (rows, cols) = req.dims;
    let (tcols, trows) = target_size;
    let (rf, cf) = (rows as f32, cols as f32);

    let extent = req.ordered_extent();
    // The quad is a sub-rectangle of NDC, so the texel map must be the
    // inverse of that sub-rect: NDC x0 -> texel 0, NDC x1 -> texel cols.
    // Assuming the full [-1, 1] range silently samples the wrong slice
    // whenever the quad is not fullscreen.
    //
    // Derivation (x axis; y is identical up to the origin sign):
    //   s = (ndc - x0) / (x1 - x0)     in [0, 1] across the quad
    //   P = tcols * w / 2              target pixels across the quad
    //   u_n = s * cols - cols / (2 * P)  nearest form
    // so   u_n = ndc * (cols / w) - x0 * cols / w - cols / (2 * P)
    // with w = x1 - x0. On a fullscreen quad (x0 = -1, w = 2) this reduces
    // to the previously verified ndc * cols/2 + cols/2 - cols/(2*tcols).
    //
    // With `inset = 0.5` the affine produces the TEXEL-CENTRE coordinate
    //   v = (px + 0.5) * cols / P - 0.5
    // for every mode. The modes then differ only in how they turn `v` into a
    // texel:
    //   * lerp modes: `floor(v)` + `fract(v)`, i.e. the four taps around the
    //     centre, which is what the independent bilinear references do.
    //   * nearest/direct: `ceil(v + 0.5) - 1`, i.e. the centre rounded UP and
    //     decremented. This equals `floor(centre)` except exactly on a texel
    //     boundary, where it takes the LEFT texel. That asymmetry is
    //     matplotlib's, not an accident: `image.py::_resample` documents that
    //     "the Agg resampler will use the right input pixel as the nearest
    //     neighbor" on an exact edge, and flips the data and transform for
    //     `interpolation='nearest'` so the left pixel wins instead.
    //
    // A reversed extent mirrors sampling inside the same interval:
    //   v' = (cols - 1) - v
    // which is the mirrored texel-centre coordinate, so both the lerp taps
    // and the rounded pick mirror consistently.
    //
    // WebGPU NDC puts y = +1 at the TOP of the viewport (D3D convention,
    // verified on device: a positive y scale renders row 0 at the top), so
    // origin Upper (row 0 at top) pairs y = +1 with texel 0: NEGATIVE y
    // scale. Lower negates it back.
    let (q_x0, q_y0, q_x1, q_y1) = (quad_ndc[0], quad_ndc[1], quad_ndc[2], quad_ndc[3]);
    let quad_w = (q_x1 - q_x0).abs().max(f32::MIN_POSITIVE);
    let quad_h = (q_y1 - q_y0).abs().max(f32::MIN_POSITIVE);
    let _ = (tcols, trows);
    let mode = TexelMode::of(req);
    // Every mode samples at the TARGET PIXEL CENTRE, so the inset is a
    // constant half texel and does not depend on the target size or the quad
    // width. That is what Agg does: `agg_span_image_filter.h` initialises
    // `m_dx_dbl`/`m_dy_dbl` to 0.5 for all filters, nearest included.
    //
    // The previous nearest inset was `cols / (tcols * quad_w)`, a
    // corner-space offset, which made the sampling rule depend on the
    // magnification and sampled the wrong texel on every non-integer ratio.
    let (inset_x, inset_y) = (0.5_f32, 0.5_f32);
    // Unflipped x, and the y setup before the origin sign is applied.
    let sx_u = cf / quad_w;
    let tx_u = -sx_u * q_x0 - inset_x;
    let (sy_u, ty_u) = if req.origin == Origin::Upper {
        // ndc y = +1 must land on texel 0: negative scale, pivot at q_y1.
        let s = -rf / quad_h;
        (s, -s * q_y1 - inset_y)
    } else {
        let s = rf / quad_h;
        (s, -s * q_y0 - inset_y)
    };
    let mirror_x = cf - 2.0 * inset_x;
    let mirror_y = rf - 2.0 * inset_y;
    let (sx, tx) = if extent.flip_x {
        (-sx_u, mirror_x - tx_u)
    } else {
        (sx_u, tx_u)
    };
    let (sy, ty) = if extent.flip_y {
        (-sy_u, mirror_y - ty_u)
    } else {
        (sy_u, ty_u)
    };
    let data_scale = [sx, sy, tx, ty];
    let inv_range = if vmax > vmin {
        (1.0 / (vmax - vmin)) as f32
    } else {
        0.0
    };
    ShaderParams {
        screen_quad: quad_ndc,
        data_scale,
        norm: [vmin as f32, inv_range, f32::from(req.clip), req.alpha],
        bins_mode: [req.lut.bins(), mode.tag(), cols, rows],
    }
}

/// Bytes of the params block as uploaded to the uniform buffer.
pub fn params_bytes(p: &ShaderParams) -> [u8; 64] {
    let mut out = [0_u8; 64];
    for (i, v) in p.screen_quad.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in p.data_scale.iter().enumerate() {
        out[16 + i * 4..16 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in p.norm.iter().enumerate() {
        out[32 + i * 4..32 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in p.bins_mode.iter().enumerate() {
        out[48 + i * 4..48 + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

/// Create the draw pipeline for a target format and sample count.
///
/// Blend: premultiplied Source-over, matching the product target contract
/// (encoded * alpha stored, `Rgba8Unorm`).
pub fn create_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("spike-image-pl"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("spike-image-pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(premultiplied_source_over()),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: sample_count,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

/// Premultiplied Source-over blend state, the product contract.
pub fn premultiplied_source_over() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

/// Bind group layout: params uniform, data sampler+texture, LUT
/// sampler+texture.
pub fn create_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("spike-image-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // unwrap on infallible test fixtures
mod tests {
    use super::*;
    use crate::candidate::colors::tests_lut;
    use crate::candidate::request::DataPath;

    fn req(origin: Origin, interp: InterpMode, extent: [f64; 4]) -> ImageRequest {
        ImageRequest {
            dims: (4, 8),
            extent,
            origin,
            interp,
            path: DataPath::ScalarGpu,
            vmin: Some(0.0),
            vmax: Some(1.0),
            clip: false,
            alpha: 1.0,
            lut: tests_lut(8),
        }
    }

    /// Frame-driver shape: 8 rows x 16 cols on a 64x32 target.
    fn frame_req(origin: Origin, extent: [f64; 4]) -> ImageRequest {
        ImageRequest {
            dims: (8, 16),
            extent,
            origin,
            interp: InterpMode::Nearest,
            path: DataPath::ScalarGpu,
            vmin: Some(0.0),
            vmax: Some(1.0),
            clip: false,
            alpha: 1.0,
            lut: tests_lut(8),
        }
    }

    #[test]
    fn params_bytes_roundtrip_layout() {
        let p = ShaderParams {
            screen_quad: [-1.0, -1.0, 1.0, 1.0],
            data_scale: [8.0, 4.0, 0.0, 0.0],
            norm: [0.0, 1.0, 0.0, 1.0],
            bins_mode: [8, 1, 0, 0],
        };
        let b = params_bytes(&p);
        assert_eq!(b.len(), 64);
        assert_eq!(u32::from_le_bytes(b[48..52].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(b[52..56].try_into().unwrap()), 1);
    }

    #[test]
    fn texel_mode_tags_follow_interp() {
        assert_eq!(
            TexelMode::of(&req(Origin::Upper, InterpMode::Nearest, [0.0; 4])).tag(),
            0
        );
        assert_eq!(
            TexelMode::of(&req(
                Origin::Upper,
                InterpMode::ScalarBilinearPreCmap,
                [0.0; 4]
            ))
            .tag(),
            1
        );
        assert_eq!(
            TexelMode::of(&req(
                Origin::Upper,
                InterpMode::RgbaBilinearPostCmap,
                [0.0; 4]
            ))
            .tag(),
            2
        );
    }

    #[test]
    fn rgba_user_arm_gets_direct_mode() {
        // Caller-supplied RGBA8 bytes are final colours too. Falling through
        // to Nearest made the shader run the LUT over them, which wiped every
        // pixel: the frame reported 2048 violations out of 2048.
        let mut r = req(Origin::Upper, InterpMode::Nearest, [0.0; 4]);
        r.path = DataPath::Rgba8User;
        assert_eq!(TexelMode::of(&r).tag(), 3);
    }

    #[test]
    fn cpu_arm_gets_direct_mode() {
        // The CPU arm's resident texels are final premultiplied RGBA8, so a
        // nearest request picks the direct pick-and-emit mode and the LUT
        // never applies twice.
        let mut cpu_req = req(Origin::Upper, InterpMode::Nearest, [0.0; 4]);
        cpu_req.path = DataPath::Rgba8Cpu;
        assert_eq!(TexelMode::of(&cpu_req).tag(), 3);
    }

    /// Bilinear on an RGBA-resident path is a typed reject, not a silent
    /// nearest fallback.
    ///
    /// Both RGBA paths store final colours and draw through the DIRECT branch.
    /// `TexelMode::of` maps any interp to Direct for them, so a bilinear
    /// request would have rendered nearest while reporting success. The
    /// review listed that downgrade as an integration blocker, so the
    /// combination is rejected at validation instead.
    #[test]
    fn bilinear_on_rgba_resident_paths_is_rejected() {
        use crate::candidate::request::ImageError;
        for path in [DataPath::Rgba8Cpu, DataPath::Rgba8User] {
            for interp in [
                InterpMode::ScalarBilinearPreCmap,
                InterpMode::RgbaBilinearPostCmap,
            ] {
                let mut r = req(Origin::Upper, interp, [0.0; 4]);
                r.path = path;
                assert!(
                    matches!(
                        r.validate_layout(),
                        Err(ImageError::UnsupportedPathInterp { .. })
                    ),
                    "{path:?} + {interp:?} must be rejected"
                );
            }
        }
        // Nearest stays legal on every path.
        for path in [DataPath::ScalarGpu, DataPath::Rgba8Cpu, DataPath::Rgba8User] {
            let mut r = req(Origin::Upper, InterpMode::Nearest, [0.0; 4]);
            r.path = path;
            assert!(r.validate_layout().is_ok(), "{path:?} nearest");
        }
    }

    #[test]
    fn upper_origin_maps_row0_to_top() {
        // WebGPU NDC puts y = +1 at the TOP scanline (D3D convention,
        // verified on device). origin Upper draws row 0 at the top, so
        // texel y must run opposite NDC y: negative scale; Lower
        // negates back to positive.
        let p = build_params(
            &req(Origin::Upper, InterpMode::Nearest, [-0.5, 3.5, -0.5, 2.5]),
            (256, 256),
            [-1.0, -1.0, 1.0, 1.0],
            0.0,
            1.0,
        );
        assert!(p.data_scale[1] < 0.0);
        let pl = build_params(
            &req(Origin::Lower, InterpMode::Nearest, [-0.5, 3.5, -0.5, 2.5]),
            (256, 256),
            [-1.0, -1.0, 1.0, 1.0],
            0.0,
            1.0,
        );
        assert!(pl.data_scale[1] > 0.0);
    }

    #[test]
    fn degenerate_norm_range_maps_bin0() {
        let p = build_params(
            &req(Origin::Lower, InterpMode::Nearest, [0.0; 4]),
            (8, 8),
            [-1.0, -1.0, 1.0, 1.0],
            0.5,
            0.5,
        );
        assert_eq!(p.norm[1], 0.0);
    }

    /// The NDC->texel chain must land on the texel-CENTRE coordinate
    /// `v = (px + 0.5) * cols / tcols - 0.5`, the same coordinate the
    /// references use.
    /// The device's NDC convention (verified on device) puts y = +1 at the
    /// TOP scanline, so framebuffer row `py` sees ndc_y = 1 - 2*(py+0.5)/H.
    fn texel_at_pixel(p: &ShaderParams, px: u32, py: u32, t: (u32, u32)) -> (f32, f32) {
        let ndc_x = (f32::from(px as u16) + 0.5) * 2.0 / (t.0 as f32) - 1.0;
        let ndc_y = 1.0 - (f32::from(py as u16) + 0.5) * 2.0 / (t.1 as f32);
        let ds = p.data_scale;
        (ds[0] * ndc_x + ds[2], ds[1] * ndc_y + ds[3])
    }

    /// Same as `texel_at_pixel`, but for a quad that covers a sub-rectangle
    /// of NDC. The fragment's NDC is interpolated from the quad corners, so
    /// a pixel inside a partial quad has the same NDC it would have had on
    /// a fullscreen quad (NDC does not depend on the quad).
    fn texel_at_ndc(p: &ShaderParams, ndc_x: f32, ndc_y: f32) -> (f32, f32) {
        let ds = p.data_scale;
        (ds[0] * ndc_x + ds[2], ds[1] * ndc_y + ds[3])
    }

    #[test]
    fn params_map_pixels_onto_reference_texels() {
        // 8x16 image on a 64x32 target, every origin/flip combination.
        let t = (64_u32, 32_u32);
        for (origin, extent) in [
            (Origin::Upper, [-0.5_f64, 15.5, -0.5, 7.5]),
            (Origin::Lower, [-0.5, 15.5, -0.5, 7.5]),
            (Origin::Upper, [15.5, -0.5, -0.5, 7.5]),
            (Origin::Lower, [-0.5, 15.5, 7.5, -0.5]),
        ] {
            let p = build_params(
                &frame_req(origin, extent),
                t,
                [-1.0, -1.0, 1.0, 1.0],
                0.0,
                1.0,
            );
            // The pick rule lives in ONE place, `reference::nearest_source_index`,
            // so the host mapping and the CPU reference cannot drift apart and
            // silently certify each other.
            let pick = |q: u32, src: u32, dst: u32| -> f32 {
                crate::reference::nearest_source_index(q, src, dst) as f32
            };
            for py in 0..t.1 {
                for px in 0..t.0 {
                    let (fx, fy) = texel_at_pixel(&p, px, py, t);
                    let row = match origin {
                        Origin::Upper => pick(py, 8, t.1),
                        Origin::Lower => pick(t.1 - 1 - py, 8, t.1),
                    };
                    let col = pick(px, 16, t.0);
                    let (want_x, want_y) = (extent[0] > extent[1], extent[2] > extent[3]);
                    let want_x = if want_x { 15.0 - col } else { col };
                    let want_y = if want_y { 7.0 - row } else { row };
                    assert!(
                        (fx - want_x).abs() <= 0.5 + f32::EPSILON * 8.0
                            && (fy - want_y).abs() <= 0.5 + f32::EPSILON * 8.0,
                        "{origin:?} {extent:?} px=({px},{py}): centre ({fx},{fy}) must round to ({want_x},{want_y})"
                    );
                }
            }
        }
    }

    /// EVERY mode must sample at the texel CENTRE
    /// `v = (px + 0.5) * cols / P - 0.5`.
    ///
    /// The previous contract had nearest sample at CORNERS and lerp at
    /// centres. That split was wrong, and the 4x2 gated geometry could not
    /// see it: at integer magnification the two rules coincide. On a
    /// non-integer ratio they diverge, which is exactly what the review
    /// found by reading Agg's 0.5 filter offset. Both rules now agree with
    /// the locked baseline table in `reference::tests`.
    #[test]
    fn all_modes_sample_at_texel_centres() {
        let t = (64_u32, 32_u32);
        let (rows, cols) = (8.0_f64, 16.0_f64);
        let extent = [-0.5_f64, 15.5, -0.5, 7.5];
        for interp in [
            InterpMode::Nearest,
            InterpMode::ScalarBilinearPreCmap,
            InterpMode::RgbaBilinearPostCmap,
        ] {
            let mut r = frame_req(Origin::Upper, extent);
            r.interp = interp;
            let p = build_params(&r, t, [-1.0, -1.0, 1.0, 1.0], 0.0, 1.0);
            for px in 0..t.0 {
                for py in 0..t.1 {
                    let (fx, fy) = texel_at_pixel(&p, px, py, t);
                    let corner_x = f64::from(px) * cols / 64.0;
                    let corner_y = f64::from(py) * rows / 32.0;
                    let centre_x = (f64::from(px) + 0.5) * cols / 64.0 - 0.5;
                    let centre_y = (f64::from(py) + 0.5) * rows / 32.0 - 0.5;
                    let _ = (corner_x, corner_y);
                    assert!(
                        (f64::from(fx) - centre_x).abs() < 1e-4,
                        "{interp:?} px=({px},{py}) x: got {fx} want centre {centre_x}"
                    );
                    assert!(
                        (f64::from(fy) - centre_y).abs() < 1e-4,
                        "{interp:?} px=({px},{py}) y: got {fy} want centre {centre_y}"
                    );
                }
            }
        }
    }

    /// Emulate the shader's bilinear branches from `data_scale` alone and
    /// compare against the independent same-semantics references.
    ///
    /// This runs on the CPU, so it isolates the MAPPING from device float
    /// behaviour: if the emulation disagrees with the reference, the host
    /// geometry is wrong (that is how the half-texel bug was found). If it
    /// agrees, any remaining device difference is arithmetic, not address
    /// space. The structure mirrors `image.wgsl`: `floor` to the base texel,
    /// `clamp` to the edges, one `mix` per axis.
    ///
    /// Signatures compared: 1:1 (texel centres must align exactly), integer
    /// upscale, non-integer downscale, non-fullscreen quad, reversed extent on
    /// either axis, and the NaN neighbourhood of the frozen field.
    fn emulate_and_compare(
        req: &ImageRequest,
        data: &[f32],
        norm: &crate::candidate::colors::NormParams,
        target: (u32, u32),
        quad: [f32; 4],
    ) -> (i32, usize, usize) {
        use crate::reference::{render_reference_rgba_bilinear, render_reference_scalar_bilinear};
        let p = build_params(req, target, quad, norm.vmin, norm.vmax);
        let (rows, cols) = req.dims;

        // Rasterisation coverage: only pixel centres inside the quad produce
        // fragments. The covered pixels form a contiguous block, and the
        // quad spans the whole image across exactly that block, so the
        // reference must be rendered at the BLOCK's size, not the target's.
        let x_lo = quad[0].min(quad[2]);
        let x_hi = quad[0].max(quad[2]);
        let y_lo = quad[1].min(quad[3]);
        let y_hi = quad[1].max(quad[3]);
        let mut bx0 = target.0;
        let mut bx1 = 0_u32;
        let mut by0 = target.1;
        let mut by1 = 0_u32;
        for py in 0..target.1 {
            for px in 0..target.0 {
                let ndc_x = (px as f32 + 0.5) * 2.0 / target.0 as f32 - 1.0;
                let ndc_y = 1.0 - (py as f32 + 0.5) * 2.0 / target.1 as f32;
                if ndc_x >= x_lo && ndc_x <= x_hi && ndc_y >= y_lo && ndc_y <= y_hi {
                    bx0 = bx0.min(px);
                    bx1 = bx1.max(px);
                    by0 = by0.min(py);
                    by1 = by1.max(py);
                }
            }
        }
        assert!(bx1 >= bx0 && by1 >= by0, "quad covers no pixel centre");
        let block = (bx1 - bx0 + 1, by1 - by0 + 1);

        let want = match req.interp {
            InterpMode::ScalarBilinearPreCmap => {
                render_reference_scalar_bilinear(req, data, norm, block)
            }
            _ => render_reference_rgba_bilinear(req, data, norm, block),
        };
        let clamp_texel = |r: i32, c: i32| -> (u32, u32) {
            (
                r.clamp(0, rows as i32 - 1) as u32,
                c.clamp(0, cols as i32 - 1) as u32,
            )
        };
        let sample = |r: i32, c: i32| -> f32 {
            let (rr, cc) = clamp_texel(r, c);
            data[(rr * cols + cc) as usize]
        };
        let mapped = |r: i32, c: i32| -> [u8; 4] {
            let (rr, cc) = clamp_texel(r, c);
            crate::candidate::colors::color_of(data[(rr * cols + cc) as usize], norm, &req.lut)
        };

        let mut got = vec![0_u8; want.len()];
        for py in by0..=by1 {
            for px in bx0..=bx1 {
                let (u_col, u_row) = texel_at_pixel(&p, px, py, target);
                let (fr, fc) = (u_row.floor(), u_col.floor());
                let (fy, fx) = (u_row - fr, u_col - fc);
                let (ri, ci) = (fr as i32, fc as i32);
                let base = (((py - by0) * block.0 + (px - bx0)) * 4) as usize;
                if req.interp == InterpMode::ScalarBilinearPreCmap {
                    let top = sample(ri, ci) * (1.0 - fx) + sample(ri, ci + 1) * fx;
                    let bottom = sample(ri + 1, ci) * (1.0 - fx) + sample(ri + 1, ci + 1) * fx;
                    let v = top * (1.0 - fy) + bottom * fy;
                    let rgba = crate::candidate::colors::color_of(v, norm, &req.lut);
                    got[base..base + 4].copy_from_slice(&rgba);
                } else {
                    let (c00, c10, c01, c11) = (
                        mapped(ri, ci),
                        mapped(ri, ci + 1),
                        mapped(ri + 1, ci),
                        mapped(ri + 1, ci + 1),
                    );
                    for k in 0..4 {
                        let top = f32::from(c00[k]) * (1.0 - fx) + f32::from(c10[k]) * fx;
                        let bottom = f32::from(c01[k]) * (1.0 - fx) + f32::from(c11[k]) * fx;
                        let v = top * (1.0 - fy) + bottom * fy;
                        got[base + k] = v.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
        let mut worst = 0_i32;
        let mut differing = 0_usize;
        for (a, b) in got.iter().zip(want.iter()) {
            let diff = i32::from(*a).abs_diff(i32::from(*b));
            worst = worst.max(diff as i32);
            if diff > 1 {
                differing += 1;
            }
        }
        (worst, differing, (block.0 * block.1) as usize)
    }

    #[test]
    fn host_mapping_matches_bilinear_references_across_geometries() {
        use crate::candidate::colors::NormParams;
        use crate::reference::field;

        let norm = NormParams {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
        };
        let data = field(8, 16, 42);
        // (target, quad, dims, extent, origin, label)
        #[allow(clippy::type_complexity)] // one literal table is clearer than a struct
        let cases: [(u32, u32, [f32; 4], (u32, u32), [f64; 4], Origin, &str); 7] = [
            (
                64,
                32,
                [-1.0, -1.0, 1.0, 1.0],
                (8, 16),
                [-0.5, 15.5, -0.5, 7.5],
                Origin::Upper,
                "integer upscale 4x2",
            ),
            (
                16,
                8,
                [-1.0, -1.0, 1.0, 1.0],
                (8, 16),
                [-0.5, 15.5, -0.5, 7.5],
                Origin::Upper,
                "1:1 pixel centres",
            ),
            (
                10,
                5,
                [-1.0, -1.0, 1.0, 1.0],
                (8, 16),
                [-0.5, 15.5, -0.5, 7.5],
                Origin::Upper,
                "non-integer downscale 8x16 -> 10x5",
            ),
            (
                64,
                32,
                [0.0, -1.0, 1.0, 0.0],
                (8, 16),
                [-0.5, 15.5, -0.5, 7.5],
                Origin::Lower,
                "non-fullscreen quad, upper-right",
            ),
            (
                64,
                32,
                [-1.0, -1.0, 1.0, 1.0],
                (8, 16),
                [15.5, -0.5, -0.5, 7.5],
                Origin::Upper,
                "reversed x extent",
            ),
            (
                64,
                32,
                [-1.0, -1.0, 1.0, 1.0],
                (8, 16),
                [-0.5, 15.5, 7.5, -0.5],
                Origin::Upper,
                "reversed y extent",
            ),
            (
                64,
                32,
                [-1.0, -1.0, 1.0, 1.0],
                (8, 16),
                [15.5, -0.5, 7.5, -0.5],
                Origin::Lower,
                "reversed both axes",
            ),
        ];
        for interp in [
            InterpMode::ScalarBilinearPreCmap,
            InterpMode::RgbaBilinearPostCmap,
        ] {
            for (tw, th, quad, dims, extent, origin, label) in cases {
                let mut r = frame_req(origin, extent);
                r.dims = dims;
                r.interp = interp;
                let data = if dims == (8, 16) {
                    data.clone()
                } else {
                    field(dims.0, dims.1, 42)
                };
                let (worst, differing, compared) =
                    emulate_and_compare(&r, &data, &norm, (tw, th), quad);
                assert!(
                    worst <= 1,
                    "{interp:?} {label}: worst={worst} differing_bytes={differing} of {compared}"
                );
            }
        }
    }

    /// A quad covering half the viewport in each axis must still span the
    /// whole image: the left quarter of the quad samples the image's left
    /// quarter, not its left eighth. Regression for the review finding that
    /// `data_scale` assumed a fullscreen [-1, 1] quad.
    #[test]
    fn partial_quad_maps_the_whole_image_across_its_own_span() {
        // Quad occupies NDC x in [0, 1], y in [-1, 0].
        let quad = [0.0_f32, -1.0, 1.0, 0.0];
        let p = build_params(
            &frame_req(Origin::Lower, [-0.5, 15.5, -0.5, 7.5]),
            (64, 32),
            quad,
            0.0,
            1.0,
        );
        // A sub-rect quad must span the whole image across its own NDC span.
        // The coordinate is the TEXEL CENTRE, so the quad's edges sit half a
        // texel outside texels 0 and cols-1, and its midpoint between texels
        // 7 and 8 (i.e. 7.5) rather than on texel 8.
        let texel_per_ndc_x = p.data_scale[0];
        let texel_per_ndc_y = p.data_scale[1];
        assert!(texel_per_ndc_x > 0.0 && texel_per_ndc_y > 0.0);
        let (left, _) = texel_at_ndc(&p, 0.0, -1.0);
        let (right, _) = texel_at_ndc(&p, 1.0, -1.0);
        assert!(
            (left + 0.5).abs() < f32::EPSILON * 16.0 + 1e-5,
            "quad left edge should map to -0.5 texel (centre of texel 0), got {left}"
        );
        assert!(
            (right - 15.5).abs() < f32::EPSILON * 16.0 + 1e-5,
            "quad right edge should map to 15.5 (centre of texel 15), got {right}"
        );
        let (mid, _) = texel_at_ndc(&p, 0.5, -1.0);
        assert!(
            (mid - 7.5).abs() < 1e-5,
            "quad midpoint should sit between texels 7 and 8, got {mid}"
        );
    }

    /// A fullscreen quad must produce byte-identical params to the verified
    /// pre-refactor formula, so the sub-rect generalisation cannot have moved
    /// the gated frames.
    #[test]
    fn fullscreen_quad_keeps_the_original_mapping() {
        let p = build_params(
            &frame_req(Origin::Upper, [-0.5, 15.5, -0.5, 7.5]),
            (64, 32),
            [-1.0, -1.0, 1.0, 1.0],
            0.0,
            1.0,
        );
        // dims (8, 16) at target (64, 32), fullscreen quad, origin Upper:
        //   sx = 16/2 = 8, sy = -8/2 = -4
        //   tx = 8 - 0.5 = 7.5      (half a texel, not cols/(2*tcols))
        //   ty = -( -(-4) * 1 ) - 0.5 = 4 - 0.5 = 3.5
        // The previous expectation (7.875 / 3.875) baked in the corner-space
        // inset `cols / (2 * tcols)`, which only matches texel centres when
        // the magnification is exactly integral.
        assert!((p.data_scale[0] - 8.0).abs() < 1e-6);
        assert!((p.data_scale[1] + 4.0).abs() < 1e-6);
        assert!((p.data_scale[2] - 7.5).abs() < 1e-6);
        assert!((p.data_scale[3] - 3.5).abs() < 1e-6);
    }
}
