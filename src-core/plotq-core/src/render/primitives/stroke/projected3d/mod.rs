//! Bounded GPU adapter from projected edges to the solid stroke ABI.

use super::{
    LineAppearance, LineCap, LineError, LineJoin, LineTargetInfo,
    pipeline::{LinePipelines, create_pipelines},
    resources::{LineUniformInput, LineUniforms},
    round_geometry::arc_segments_for_half_width,
};
use crate::render::core::diagnostics::validation::ValidationScope;
use crate::render::projection3d::{EDGE_BYTES, ResidentSegments};
use wgpu::util::DeviceExt;

const BLOCK: u32 = 128;
/// Workload limit for the current single-level block-prefix scan.
pub const MAX_EDGES: u32 = 262_144;

/// Immutable appearance and viewport of the first-pixel route.
#[derive(Clone, Copy)]
pub struct Stroke3dStyle {
    /// Physical stroke width in pixels.
    pub width_px: f32,
    /// Opaque RGB in sRGB encoding.
    pub rgb_srgb: [f32; 3],
    /// Standard solid cap and join styles, including round tessellation.
    pub appearance: LineAppearance,
    /// Matplotlib projected coordinate ranges mapped to the full target.
    pub projected_bounds: [[f64; 2]; 2],
}

/// Pipeline objects shared by 3D strokes on one target format/sample count.
#[derive(Clone)]
pub struct Stroke3dPipeline {
    compact_layout: wgpu::BindGroupLayout,
    compact: [wgpu::ComputePipeline; 3],
    #[cfg(feature = "test-hooks")]
    direct_probe: wgpu::ComputePipeline,
    stroke: LinePipelines,
    sample_count: u32,
}

impl Stroke3dPipeline {
    /// Compile the adapter and the existing stroke pipelines.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, LineError> {
        let scope = ValidationScope::new(&device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ projected stroke compaction"),
            source: wgpu::ShaderSource::Wgsl(include_str!("compact.wgsl").into()),
        });
        let entries = std::array::from_fn::<_, 6, _>(|i| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: i == 0 },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        });
        let compact_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("PlotQ compaction storage layout"),
            entries: &entries,
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PlotQ compaction pipeline layout"),
            bind_group_layouts: &[Some(&compact_layout)],
            immediate_size: 0,
        });
        let compact = ["scan_edges", "scan_blocks", "scatter"].map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        #[cfg(feature = "test-hooks")]
        let direct_probe = {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("PlotQ direct compaction probe"),
                source: wgpu::ShaderSource::Wgsl(include_str!("direct_probe.wgsl").into()),
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("PlotQ direct compaction probe"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("compact_direct"),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        if let Some(error) = scope.finish() {
            return Err(LineError::Pipeline(error.to_string()));
        }
        Ok(Self {
            compact_layout,
            compact,
            #[cfg(feature = "test-hooks")]
            direct_probe,
            stroke: create_pipelines(device, format, sample_count)?,
            sample_count,
        })
    }
}

/// Resident adapter buffers bound to one projection source and pipeline.
pub struct ProjectedStroke3d {
    pipeline: Stroke3dPipeline,
    compact_bindings: wgpu::BindGroup,
    draw_bindings: wgpu::BindGroup,
    args: wgpu::Buffer,
    blocks: u32,
    buffer_bytes: u64,
    init_uniform_bytes: u64,
    round_cap: bool,
    round_join: bool,
    #[cfg(feature = "test-hooks")]
    edges: u32,
}

impl ProjectedStroke3d {
    /// Allocate scratch and prepare a fixed style; no source points are copied.
    pub fn new(
        device: &wgpu::Device,
        pipeline: &Stroke3dPipeline,
        source: &ResidentSegments,
        target: LineTargetInfo,
        style: Stroke3dStyle,
    ) -> Result<Self, LineError> {
        let edges = source.output().size() / EDGE_BYTES;
        if edges == 0 || edges > u64::from(MAX_EDGES) {
            return Err(LineError::LimitExceeded {
                resource: "projected stroke edges",
                required: edges,
                limit: u64::from(MAX_EDGES),
            });
        }
        style.appearance.validate()?;
        if !style.rgb_srgb.into_iter().all(|c| (0.0..=1.0).contains(&c))
            || target.width == 0
            || target.height == 0
            || target.sample_count != pipeline.sample_count
        {
            return Err(LineError::InvalidConfiguration {
                name: "projected stroke style/target",
            });
        }
        let span = style.projected_bounds.map(|[lo, hi]| hi - lo);
        if !span.into_iter().all(|x| x.is_finite() && x > 0.0) {
            return Err(LineError::InvalidConfiguration {
                name: "projected stroke bounds",
            });
        }
        let point_count = 2 * edges as u32;
        let half_width = style.width_px * 0.5;
        let [r, g, b] = style.rgb_srgb;
        let uniforms = LineUniforms::new(LineUniformInput {
            anchor_offset: style.projected_bounds.map(|[lo, _]| -lo),
            scale: [
                f64::from(target.width) / span[0],
                f64::from(target.height) / span[1],
            ],
            target,
            half_width,
            appearance: style.appearance,
            arc_segments: arc_segments_for_half_width(f64::from(half_width))?,
            color_srgb: [r, g, b, 1.0],
            point_count,
            point_base: 0,
        })?;
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("PlotQ projected stroke uniforms"),
            contents: &uniforms.to_bytes(),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let blocks = (edges as u32).div_ceil(BLOCK);
        let make = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let points = make(
            "PlotQ projected stroke nodes",
            u64::from(point_count) * 8,
            storage,
        );
        let runs = make(
            "PlotQ projected stroke runs",
            u64::from(point_count) * 4,
            storage,
        );
        let local = make("PlotQ edge-local prefixes", edges * 8, storage);
        let block = make("PlotQ block prefixes", u64::from(blocks) * 8, storage);
        let arcs = arc_segments_for_half_width(f64::from(half_width))?;
        let mut arguments = [0u32; 14];
        arguments[12] = super::round_geometry::cap_vertex_stride(arcs) as u32;
        arguments[13] = super::round_geometry::join_vertex_stride(arcs) as u32;
        let argument_bytes: Vec<_> = arguments.into_iter().flat_map(u32::to_le_bytes).collect();
        let args = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("PlotQ stroke indirect arguments"),
            contents: &argument_bytes,
            usage: storage | wgpu::BufferUsages::INDIRECT,
        });
        let bind = |label, layout: &wgpu::BindGroupLayout, buffers: &[&wgpu::Buffer]| {
            let entries = buffers
                .iter()
                .enumerate()
                .map(|(i, buffer)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: buffer.as_entire_binding(),
                })
                .collect::<Vec<_>>();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &entries,
            })
        };
        let compact_bindings = bind(
            "PlotQ stroke compaction bindings",
            &pipeline.compact_layout,
            &[source.output(), &points, &runs, &local, &block, &args],
        );
        let draw_bindings = bind(
            "PlotQ projected stroke draw bindings",
            &pipeline.stroke.bind_group_layout,
            &[&uniform, &points, &runs],
        );
        let buffer_bytes = [&uniform, &points, &runs, &local, &block, &args]
            .into_iter()
            .map(wgpu::Buffer::size)
            .sum();
        Ok(Self {
            pipeline: pipeline.clone(),
            compact_bindings,
            draw_bindings,
            args,
            blocks,
            buffer_bytes,
            init_uniform_bytes: uniform.size(),
            round_cap: style.appearance.cap == LineCap::Round,
            round_join: style.appearance.join == LineJoin::Round,
            #[cfg(feature = "test-hooks")]
            edges: edges as u32,
        })
    }

    /// Explicit adapter construction and initialized style-uniform uploads.
    pub fn transfer_stats(&self) -> crate::render::Transfer3dStats {
        crate::render::Transfer3dStats {
            uniform_bytes: self.init_uniform_bytes,
            uniform_writes: 1,
            buffer_creations: 6,
            bind_group_creations: 2,
            ..Default::default()
        }
    }

    /// Requested resident adapter buffer bytes, excluding projection and driver allocation overhead.
    pub fn buffer_bytes(&self) -> u64 {
        self.buffer_bytes
    }

    /// Encode GPU compaction after source projection and before drawing.
    pub fn encode_compaction(&self, encoder: &mut wgpu::CommandEncoder) {
        for (pipeline, groups) in self
            .pipeline
            .compact
            .iter()
            .zip([self.blocks, 1, self.blocks])
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("PlotQ projected stroke compaction"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.compact_bindings, &[]);
            pass.dispatch_workgroups(groups, 1, 1);
        }
    }

    #[cfg(feature = "test-hooks")]
    pub(crate) fn supports_direct_probe(&self) -> bool {
        self.edges <= 4096
    }

    #[cfg(feature = "test-hooks")]
    pub(crate) fn encode_direct_probe(&self, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("PlotQ direct compaction probe"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline.direct_probe);
        pass.set_bind_group(0, &self.compact_bindings, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }

    #[cfg(feature = "test-hooks")]
    pub(crate) fn draw_direct_probe(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(0, &self.draw_bindings, &[0]);
        for pipeline in [&self.pipeline.stroke.segment, &self.pipeline.stroke.join] {
            pass.set_pipeline(pipeline);
            pass.draw(0..self.edges * 12, 0..1);
        }
    }

    /// Draw using the existing solid segment and join implementations.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(0, &self.draw_bindings, &[0]);
        pass.set_pipeline(&self.pipeline.stroke.segment);
        pass.draw_indirect(&self.args, 0);
        pass.set_pipeline(&self.pipeline.stroke.join);
        pass.draw_indirect(&self.args, 0);
        if self.round_cap {
            pass.set_pipeline(&self.pipeline.stroke.disc_cap);
            pass.draw_indirect(&self.args, 16);
        }
        if self.round_join {
            pass.set_pipeline(&self.pipeline.stroke.disc_join);
            pass.draw_indirect(&self.args, 32);
        }
    }
}
