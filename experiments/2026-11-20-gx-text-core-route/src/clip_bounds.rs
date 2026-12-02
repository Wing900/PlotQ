//! A6: does an open clip bound survive as `+/-inf` all the way to the fragment?
//!
//! The product encodes "no clip" as `[-inf, -inf, +inf, +inf]`. That value
//! travels to the fragment shader through an ordinary varying, and the question
//! this stage answers is whether it arrives intact on this device.
//!
//! The measurement deliberately avoids the colour path. A previous attempt
//! encoded geometry into the colour channels and read it back from a PNG; an
//! sRGB target plus alpha blending makes those bytes unusable as numbers, so
//! that probe was withdrawn. Here the vertex stage and the fragment stage each
//! write what they received into a storage buffer, and the CPU reads that
//! buffer back byte for byte.
//!
//! Two arms, identical in every other way:
//!
//! - `inf`      — the bounds the product's `pack_clip(None)` produces,
//! - `finite`   — `+/-1e6`, the same meaning without non-finite values.
//!
//! A third arm re-runs the `inf` case with the clip marked `@interpolate(flat)`
//! to separate "the value arrived wrong" from "the value arrived wrong after
//! interpolation".

use std::path::Path;

use serde_json::json;

use crate::config;
use crate::gpu::Gpu;
use crate::suite::{StageResult, Status};

/// One flat record of what one fragment observed.
#[derive(Debug, Clone, Copy)]
pub struct FragmentProbe {
    /// Index of the instance the fragment came from.
    pub instance: u32,
    /// Clip bounds as the vertex stage saw them.
    pub clip_vertex: [f32; 4],
    /// Clip bounds as the fragment stage saw them, after interpolation.
    pub clip_fragment: [f32; 4],
    /// World position of the fragment centre.
    pub world: [f32; 2],
    /// 1 when the product's `outside || discard` predicate fires for this
    /// fragment, i.e. when the product would drop it.
    pub outside: u32,
    /// 1 when the fragment stage was reached at all.
    pub reached: u32,
}

/// Which bound encoding an arm uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundKind {
    /// `[-inf, -inf, +inf, +inf]`, the product's open bounds.
    Infinite,
    /// `[-1e6, -1e6, +1e6, +1e6]`.
    Finite,
}

impl BoundKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Infinite => "inf",
            Self::Finite => "finite",
        }
    }

    pub fn bounds(self) -> [f32; 4] {
        match self {
            Self::Infinite => [
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
                f32::INFINITY,
                f32::INFINITY,
            ],
            Self::Finite => [-1.0e6, -1.0e6, 1.0e6, 1.0e6],
        }
    }
}

/// What one arm measured.
#[derive(Debug, Clone)]
pub struct ArmResult {
    pub arm: &'static str,
    pub bound: BoundKind,
    pub flat_clip: bool,
    /// Fragments that wrote a record.
    pub fragments: u32,
    /// Fragments whose vertex-stage clip was bit-identical to what was sent.
    pub vertex_clip_intact: u32,
    /// Fragments whose fragment-stage clip was bit-identical to the vertex stage.
    pub fragment_clip_intact: u32,
    /// Fragments the product's predicate discards.
    pub discarded: u32,
    /// Fragments the product's predicate keeps, which is what actually draws.
    pub drawn: u32,
    /// The four comparisons from one fragment, in predicate order:
    /// `world.x < clip.x`, `world.y < clip.y`, `world.x >= clip.z`,
    /// `world.y >= clip.w`.
    pub cmp_sample: Option<[u32; 4]>,
    /// One sample per field, for the report.
    pub sample: Option<FragmentProbe>,
}

impl ArmResult {
    /// The stage passes when every fragment kept the bounds it was given and the
    /// product's own predicate agrees with the open bounds it was handed.
    pub fn is_clean(&self) -> bool {
        self.fragments > 0
            && self.vertex_clip_intact == self.fragments
            && self.fragment_clip_intact == self.fragments
            && self.discarded == 0
    }
}

const PROBE_WGSL: &str = r#"
// Probe the clip path with a storage buffer instead of the colour target.
//
// Byte layout of one record (32 bytes):
//   instance: u32, reached: u32, inside: u32, _pad: u32,
//   clip_vertex: vec4<f32>, clip_fragment: vec4<f32>, world: vec2<f32>, _pad2: vec2<f32>
struct Label {
    origin: vec2<f32>,
    sin_cos: vec2<f32>,
    color: u32,
    visible: u32,
    _pad0: u32,
    _pad1: u32,
    clip: vec4<f32>,
};

struct Record {
    instance: u32,
    reached: u32,
    outside: u32,
    _pad: u32,
    clip_vertex: vec4<f32>,
    clip_fragment: vec4<f32>,
    world: vec2<f32>,
    cmp_lo_x: u32,
    cmp_lo_y: u32,
    cmp_hi_x: u32,
    cmp_hi_y: u32,
};

@group(0) @binding(0) var<storage, read> labels: array<Label>;
@group(1) @binding(0) var<storage, read_write> records: array<Record>;
@group(2) @binding(0) var<uniform> params: vec4<f32>;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) clip: vec4<f32>,
    @location(2) @interpolate(flat) instance: u32,
    @location(3) @interpolate(flat) clip_vertex: vec4<f32>,
    // The corner this vertex represents, passed flat. The fragment stage needs it
    // to give each of the quad's four corners its own record; deriving it from
    // the world position (as an earlier version did) collapses the four corners
    // into one whenever the position is NaN.
    @location(4) @interpolate(flat) corner_index: u32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    let label = labels[instance_index];
    let corner = vec2<f32>(f32(vertex_index & 1u), f32((vertex_index >> 1u) & 1u));
    var out: VertexOutput;
    out.position = vec4<f32>(corner.x * 2.0 - 1.0, corner.y * 2.0 - 1.0, 0.0, 1.0);
    out.world = label.origin + corner * 16.0;
    out.clip = label.clip;
    out.instance = instance_index;
    out.clip_vertex = label.clip;
    out.corner_index = vertex_index;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let index = in.instance * 4u + in.corner_index;
    // The product's own predicate, copied from `resident.wgsl`: it tests
    // *outside* and discards. The earlier probe tested `inside &&`, which gives
    // the opposite answer for NaN -- NaN compares false against everything, so
    // `inside &&` is false (reads as "refused") while `outside ||` is also false
    // (reads as "not discarded"). Measuring the product's form is the only way
    // the result can be attributed to the product.
    let outside = in.world.x < in.clip.x
        || in.world.y < in.clip.y
        || in.world.x >= in.clip.z
        || in.world.y >= in.clip.w;
    // Record first, then run the product's own control flow. Writing the record
    // before the discard is what lets the measurement see a dropped fragment at
    // all; computing `outside` and stopping there would report a decision the
    // product never acted on.
    records[index].instance = in.instance;
    records[index].reached = 1u;
    // `outside` is derived from the same four recorded comparisons rather than
    // from a second expression over the same operands. Two independent
    // expressions over identical inputs must agree, and when they did not the
    // disagreement was in the reading, not the device -- so the record now has
    // exactly one source for the decision.
    let tl = select(0u, 1u, in.world.x < in.clip.x);
    let ty = select(0u, 1u, in.world.y < in.clip.y);
    let hx = select(0u, 1u, in.world.x >= in.clip.z);
    let hy = select(0u, 1u, in.world.y >= in.clip.w);
    records[index].outside = tl | ty | hx | hy;
    records[index].clip_vertex = in.clip_vertex;
    records[index].clip_fragment = in.clip;
    records[index].world = in.world;
    // The four comparisons separately, so a result that disagrees with the
    // measured device semantics can be attributed to the exact term instead of
    // being read as one opaque boolean.
    records[index].cmp_lo_x = tl;
    records[index].cmp_lo_y = ty;
    records[index].cmp_hi_x = hx;
    records[index].cmp_hi_y = hy;
    if outside {
        discard;
    }
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
"#;

/// Bytes per probe record.
const RECORD_BYTES: usize = 80;

/// Run A6.
pub fn run_suite(out: &Path) -> StageResult {
    let gpu = match Gpu::new(config::WIDTH, config::HEIGHT) {
        Ok(gpu) => gpu,
        Err(error) => {
            return StageResult::blocked("A6", "cannot create a device", error);
        }
    };

    // Before attributing anything to the product, measure what the device
    // computes for the two comparisons the product's predicate is built from.
    let nan_path = out.join("runs").join("a6-nan-semantics.json");
    let nan_cases = match crate::nan_semantics::run(&nan_path) {
        Ok(cases) => cases,
        Err(error) => {
            return StageResult::blocked(
                "A6",
                "cannot measure the device's NaN comparison semantics",
                error,
            )
        }
    };
    let nan_disagreements: Vec<&crate::nan_semantics::Case> = nan_cases
        .iter()
        .filter(|case| case.device_lt != case.rust_lt || case.device_ge != case.rust_ge)
        .collect();

    let mut results = Vec::new();
    for (bound, flat) in [
        (BoundKind::Infinite, false),
        (BoundKind::Finite, false),
        (BoundKind::Infinite, true),
    ] {
        match run_arm(&gpu, bound, flat) {
            Ok(result) => results.push(result),
            Err(error) => {
                let mut stage = StageResult::fail(
                    "A6",
                    format!("arm {} failed to run", bound.name()),
                    error,
                );
                stage.status = Status::Blocked;
                return stage;
            }
        }
    }

    let report_path = out.join("runs").join("a6-clip-bounds.json");
    let summary = results
        .iter()
        .map(|result| {
            format!(
                "{}{}: {}/{} fragments, vertex clip intact {}/{}, fragment clip intact {}/{}, \
                 product predicate draws {} discards {}",
                result.arm,
                if result.flat_clip { " (flat)" } else { "" },
                result.fragments,
                result.fragments,
                result.vertex_clip_intact,
                result.fragments,
                result.fragment_clip_intact,
                result.fragments,
                result.drawn,
                result.discarded
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    let payload = json!({
        "nan_semantics_path": nan_path.display().to_string(),
        "nan_semantics_device_matches_rust": nan_disagreements.is_empty(),
        "nan_semantics_disagreements": nan_disagreements
            .iter()
            .map(|case| json!({
                "operand": case.label,
                "left": case.left_bits,
                "right": case.right_bits,
                "device_lt": case.device_lt,
                "rust_lt": case.rust_lt,
                "device_ge": case.device_ge,
                "rust_ge": case.rust_ge,
            }))
            .collect::<Vec<_>>(),
        "flat_clip_offset_bytes": 32,
        "stride_bytes": 48,
        "arms": results.iter().map(|result| json!({
            "arm": result.arm,
            "bound": result.bound.name(),
            "flat_clip": result.flat_clip,
            "fragments": result.fragments,
            "vertex_clip_intact": result.vertex_clip_intact,
            "fragment_clip_intact": result.fragment_clip_intact,
            "four_comparisons": result.cmp_sample,
            "drawn_by_product_predicate": result.drawn,
            "discarded_by_product_predicate": result.discarded,
            // Bit patterns, not JSON numbers: an infinite or NaN value would be
            // serialised as null and the distinction that matters here would be
            // lost.
            "sample": result.sample.map(|sample| json!({
                "instance": sample.instance,
                "clip_vertex_bits": sample.clip_vertex.map(|value| format!("0x{:08x}", value.to_bits())),
                "clip_fragment_bits": sample.clip_fragment.map(|value| format!("0x{:08x}", value.to_bits())),
                "clip_vertex_is_nan": sample.clip_vertex.map(f32::is_nan),
                "clip_fragment_is_nan": sample.clip_fragment.map(f32::is_nan),
                "clip_fragment_is_infinite": sample.clip_fragment.map(f32::is_infinite),
                "world": sample.world,
                "outside_by_product_predicate": sample.outside,
                "reached": sample.reached,
            })),
        })).collect::<Vec<_>>(),
    });
    if let Err(error) = crate::suite::write_json(&report_path, &payload) {
        return StageResult::fail("A6", "cannot write the report", error.to_string());
    }

    // The stage is about one question: did an open bound survive to the
    // fragment and admit finite positions? The infinite arm answers it; the
    // other two say whether a finite sentinel or a flat interpolation changes
    // the answer, which is what a fix would rely on.
    let infinite = results.iter().find(|result| {
        result.bound == BoundKind::Infinite && !result.flat_clip
    });
    match infinite {
        Some(result) if result.is_clean() => {
            let mut stage = StageResult::pass("A6", summary, vec![
                report_path.display().to_string(),
            ]);
            stage
        }
        Some(result) => {
            // The failure is now named for what it is. `±inf` interpolated
            // through a varying arrives as a quiet NaN, and the product's
            // predicate (`world < clip || ... >= ...`) is false against NaN, so
            // nothing is discarded: the clip stops clipping. The earlier
            // wording said the opposite -- "refused finite positions", read off
            // a probe that tested `inside &&` -- and that was a defect in this
            // experiment, not in the product.
            let fragment_nan = result
                .sample
                .as_ref()
                .map(|sample| sample.clip_fragment.iter().all(|value| value.is_nan()))
                .unwrap_or(false);
            let detail = if fragment_nan {
                "the open bound arrives at the fragment stage as NaN, and the product's                  outside-or-discard predicate is false against NaN, so the fragment is drawn:                  the clip silently stops clipping"
            } else {
                "the open bound did not survive to the fragment stage intact"
            };
            let mut stage = StageResult::fail("A6", summary, detail);
            stage.evidence.push(report_path.display().to_string());
            stage
        }
        None => StageResult::blocked("A6", summary, "the infinite arm produced no result"),
    }
}

/// Run one arm and read the probe buffer back.
fn run_arm(gpu: &Gpu, bound: BoundKind, flat: bool) -> Result<ArmResult, String> {
    use wgpu::util::DeviceExt;

    let instances = 4u32;
    // One label per instance, all with the same open bounds.
    let mut label_bytes = Vec::with_capacity(instances as usize * 48);
    for index in 0..instances {
        let x = 0.0f32 + index as f32 * 37.5;
        for value in [x, 400.0f32] {
            label_bytes.extend_from_slice(&value.to_bits().to_le_bytes());
        }
        for value in [0.0f32, 1.0f32] {
            label_bytes.extend_from_slice(&value.to_bits().to_le_bytes());
        }
        label_bytes.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        label_bytes.extend_from_slice(&1u32.to_le_bytes());
        label_bytes.extend_from_slice(&0u32.to_le_bytes());
        label_bytes.extend_from_slice(&0u32.to_le_bytes());
        for value in bound.bounds() {
            label_bytes.extend_from_slice(&value.to_bits().to_le_bytes());
        }
    }

    let label_buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("a6 labels"),
        contents: &label_bytes,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let record_len = RECORD_BYTES * instances as usize * 4;
    let record_buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("a6 records"),
        size: record_len as u64,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("a6 readback"),
        size: record_len as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let params_buffer = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("a6 params"),
        contents: &[0u8; 16],
        usage: wgpu::BufferUsages::UNIFORM,
    });

    let source = if flat {
        // The same shader, with the interpolated clip marked flat, so a failure
        // can be attributed to interpolation rather than to the value itself.
        PROBE_WGSL.replace(
            "    @location(1) clip: vec4<f32>,",
            "    @location(1) @interpolate(flat) clip: vec4<f32>,",
        )
    } else {
        PROBE_WGSL.to_string()
    };

    let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("a6 probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });

    let label_layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("a6 label layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
    let record_layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("a6 record layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
    let params_layout = gpu
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("a6 params layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

    let label_bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("a6 labels"),
        layout: &label_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: label_buffer.as_entire_binding(),
        }],
    });
    let record_bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("a6 records"),
        layout: &record_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: record_buffer.as_entire_binding(),
        }],
    });
    let params_bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("a6 params"),
        layout: &params_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: params_buffer.as_entire_binding(),
        }],
    });

    let pipeline_layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("a6 pipeline layout"),
            bind_group_layouts: &[
                Some(&label_layout),
                Some(&record_layout),
                Some(&params_layout),
            ],
            immediate_size: 0,
        });
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("a6 pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("a6 encoder"),
        });
    // Clear the records so an unwritten slot is distinguishable from a written
    // one. The clear is a buffer write, not a texture, so it does not touch the
    // upload limits the other stages exercise.
    encoder.clear_buffer(&record_buffer, 0, None);
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("a6 pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &gpu.target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &label_bind, &[]);
        pass.set_bind_group(1, &record_bind, &[]);
        pass.set_bind_group(2, &params_bind, &[]);
        pass.draw(0..4, 0..instances);
    }
    encoder.copy_buffer_to_buffer(&record_buffer, 0, &readback, 0, record_len as u64);
    gpu.queue.submit(Some(encoder.finish()));

    let slice = readback.slice(..);
    let (sender, receiver) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = sender.send(result);
    });
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(60)),
        })
        .map_err(|error| format!("device poll: {error}"))?;
    receiver
        .recv()
        .map_err(|error| format!("map channel: {error}"))?
        .map_err(|error| format!("map failed: {error}"))?;
    let data = slice
        .get_mapped_range()
        .map_err(|error| format!("mapped range: {error}"))?
        .to_vec();
    readback.unmap();

    let mut result = ArmResult {
        arm: if flat { "inf-flat" } else { bound.name() },
        bound,
        flat_clip: flat,
        fragments: 0,
        vertex_clip_intact: 0,
        fragment_clip_intact: 0,
        discarded: 0,
        drawn: 0,
        cmp_sample: None,
        sample: None,
    };
    for index in 0..(instances as usize * 4) {
        let base = index * RECORD_BYTES;
        let read_u32 = |offset: usize| {
            u32::from_le_bytes([
                data[base + offset],
                data[base + offset + 1],
                data[base + offset + 2],
                data[base + offset + 3],
            ])
        };
        let read_f32 = |offset: usize| f32::from_bits(read_u32(offset));
        let reached = read_u32(4);
        if reached == 0 {
            continue;
        }
        result.fragments += 1;
        let mut clip_vertex = [0.0f32; 4];
        let mut clip_fragment = [0.0f32; 4];
        for slot in 0..4 {
            clip_vertex[slot] = read_f32(16 + slot * 4);
            clip_fragment[slot] = read_f32(32 + slot * 4);
        }
        let world = [read_f32(48), read_f32(52)];
        let outside = read_u32(8);
        let cmp = [read_u32(56), read_u32(60), read_u32(64), read_u32(68)];
        let expected = bound.bounds();
        if clip_vertex
            .iter()
            .zip(expected.iter())
            .all(|(left, right)| left.to_bits() == right.to_bits())
        {
            result.vertex_clip_intact += 1;
        }
        if clip_fragment
            .iter()
            .zip(clip_vertex.iter())
            .all(|(left, right)| left.to_bits() == right.to_bits())
        {
            result.fragment_clip_intact += 1;
        }
        if result.cmp_sample.is_none() {
            result.cmp_sample = Some(cmp);
        }
        if outside == 1 {
            result.discarded += 1;
        } else {
            result.drawn += 1;
        }
        if result.sample.is_none() {
            result.sample = Some(FragmentProbe {
                instance: read_u32(0),
                clip_vertex,
                clip_fragment,
                world,
                outside,
                reached,
            });
        }
    }
    Ok(result)
}
