use std::ops::Range;

use crate::model::{LineId, PathId};

use super::curve::CurveUpdate;
use super::resources::LineUpdate;
use super::{LineCap, LineError, LineJoin};

/// Outer-owned target metadata for one line frame.
///
/// The outer renderer creates the render pass, the single clear and the MSAA
/// resolve target. The line route only needs the viewport and sample count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineTargetInfo {
    /// Target width in physical pixels.
    pub width: u32,
    /// Target height in physical pixels.
    pub height: u32,
    /// Actual color-attachment sample count.
    pub sample_count: u32,
}

/// Work reported by one prepared line frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineDrawStats {
    /// Number of lines that produced at least one draw.
    pub line_count: u32,
    /// Compact point count across drawn lines.
    pub point_count: u32,
    /// Vertices submitted by segment strips.
    pub segment_vertex_count: u64,
    /// Vertices submitted by join strips. Zero when Round joins replace the strip.
    pub join_vertex_count: u64,
    /// Vertices submitted by the Round cap/join disc pass.
    pub disc_vertex_count: u64,
    /// Draw calls submitted by the Round cap and join passes.
    pub disc_draw_calls: u32,
    /// Total non-indexed draw calls across segment, join and disc passes.
    pub draw_calls: u32,
    /// Point bytes uploaded during this prepare call.
    pub point_upload_bytes: u64,
    /// Run-id bytes uploaded during this prepare call.
    pub run_id_upload_bytes: u64,
    /// Uniform bytes written during this prepare call.
    pub uniform_upload_bytes: u64,
    /// Buffers/bind groups created during this prepare call.
    pub buffer_creations: u32,
    /// Source points scanned on this prepare call. View-only calls report 0.
    pub data_point_scans: u64,
    /// Number of dash lines drawn this frame.
    pub dash_line_count: u32,
    /// Conservative generated dash-vertex capacity for drawn dash lines.
    pub dash_vertex_bound: u64,
    /// Dash run-range/pattern/uniform/args bytes written this prepare call.
    pub dash_upload_bytes: u64,
    /// Points scanned by the GPU dash phase pass this prepare call.
    pub dash_scan_points: u64,
    /// GPU dash tessellation passes encoded this prepare call.
    pub dash_tessellations: u32,
    /// Number of curve paths that produced a draw.
    pub curve_count: u32,
    /// Curve command records resident across drawn paths.
    pub curve_command_count: u32,
    /// Planned generated point capacity across drawn paths.
    pub curve_point_capacity: u32,
    /// Curve runs across drawn paths.
    pub curve_run_count: u32,
    /// Curve command bytes uploaded this prepare call.
    pub curve_command_upload_bytes: u64,
    /// Curve bound bytes uploaded this prepare call.
    pub curve_bound_upload_bytes: u64,
    /// Curve round-cap point bytes uploaded this prepare call.
    pub curve_cap_upload_bytes: u64,
    /// Curve flatten expansions encoded this prepare call.
    pub curve_expansions: u32,
    /// Curve source commands scanned this prepare call.
    pub curve_scanned_commands: u64,
}

/// One prepared curve path in a frame plan.
#[derive(Debug)]
pub(crate) struct PlannedCurve {
    pub(crate) id: PathId,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) cap_count: u32,
}

#[derive(Debug)]
pub(crate) struct PlannedLine {
    pub(crate) id: LineId,
    pub(crate) runs: Vec<Range<u32>>,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) arc_segments: u32,
    pub(crate) dash: bool,
}

/// Prepared frame draw list. Resource uploads have already been queued before
/// the outer render pass begins. The plan belongs to the renderer that
/// prepared it and carries that prepare generation id; encoding it after a
/// newer prepare call returns `LineError::StaleFramePlan`.
#[derive(Debug, Default)]
pub struct LineFramePlan {
    items: Vec<PlannedLine>,
    curves: Vec<PlannedCurve>,
    stats: LineDrawStats,
    frame_id: u64,
}

impl LineFramePlan {
    pub(crate) fn new(frame_id: u64) -> Self {
        Self {
            frame_id,
            ..Self::default()
        }
    }

    pub(crate) fn frame_id(&self) -> u64 {
        self.frame_id
    }

    /// Stats for this frame's prepare step.
    pub fn stats(&self) -> LineDrawStats {
        self.stats
    }

    /// Whether this frame has any line draw.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of lines with at least one finite run.
    pub fn line_count(&self) -> usize {
        self.items.len()
    }

    /// Number of curve paths with at least one finite run.
    pub fn curve_count(&self) -> usize {
        self.curves.len()
    }

    pub(crate) fn items(&self) -> &[PlannedLine] {
        &self.items
    }

    pub(crate) fn curve_items(&self) -> &[PlannedCurve] {
        &self.curves
    }

    pub(crate) fn push_curve(&mut self, update: CurveUpdate) {
        if update.command_count == 0 || update.point_capacity == 0 {
            return;
        }
        self.stats.curve_count += 1;
        self.stats.curve_command_count += update.command_count;
        self.stats.curve_point_capacity += update.point_capacity;
        self.stats.curve_run_count += update.run_count;
        self.stats.curve_command_upload_bytes += update.command_upload_bytes;
        self.stats.curve_bound_upload_bytes += update.bound_upload_bytes;
        self.stats.curve_cap_upload_bytes += update.cap_upload_bytes;
        self.stats.curve_scanned_commands += update.scanned_commands;
        self.stats.uniform_upload_bytes += update.uniform_upload_bytes;
        self.stats.buffer_creations += update.buffer_creations;
        if update.expansion_encoded {
            self.stats.curve_expansions += 1;
        }
        self.stats.draw_calls +=
            2 + u32::from(update.appearance.cap == LineCap::Round && update.cap_count > 0);
        self.curves.push(PlannedCurve {
            id: update.id,
            cap: update.appearance.cap,
            join: update.appearance.join,
            cap_count: update.cap_count,
        });
    }

    pub(crate) fn push(&mut self, id: LineId, update: LineUpdate) {
        if update.runs.is_empty() {
            return;
        }
        self.stats.line_count += 1;
        self.stats.point_count += update.plan.point_count;
        self.stats.segment_vertex_count += update.plan.segment_vertex_count;
        self.stats.join_vertex_count += update.plan.join_vertex_count;
        self.stats.disc_vertex_count += update.plan.disc_vertex_count;
        self.stats.disc_draw_calls += update.plan.disc_draw_calls;
        self.stats.draw_calls += update.plan.draw_calls;
        self.stats.point_upload_bytes += update.point_upload_bytes;
        self.stats.run_id_upload_bytes += update.run_id_upload_bytes;
        self.stats.uniform_upload_bytes += update.uniform_upload_bytes;
        self.stats.buffer_creations += update.buffer_creations;
        self.stats.data_point_scans += update.scanned_points as u64;
        let dash = update.dash;
        if let Some(dash) = dash {
            self.stats.dash_line_count += 1;
            self.stats.dash_vertex_bound += dash.vertex_bound;
            self.stats.dash_upload_bytes += dash.upload_bytes;
            self.stats.dash_scan_points += dash.scan_points;
            self.stats.dash_tessellations += dash.tessellations;
        }
        self.items.push(PlannedLine {
            id,
            runs: update.runs,
            cap: update.appearance.cap,
            join: update.appearance.join,
            arc_segments: update.arc_segments,
            dash: dash.is_some(),
        });
    }
}

pub(crate) struct LinePipelines {
    pub(crate) bind_group_layout: wgpu::BindGroupLayout,
    pub(crate) segment: wgpu::RenderPipeline,
    pub(crate) join: wgpu::RenderPipeline,
    pub(crate) disc_cap: wgpu::RenderPipeline,
    pub(crate) disc_join: wgpu::RenderPipeline,
}

pub(crate) fn create_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<LinePipelines, LineError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("GX line WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("line.wgsl").into()),
    });
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("GX line bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("GX line pipeline layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let segment = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            vertex_entry: "vs_segment",
            label: "GX line segment pipeline",
        },
    );
    let join = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            vertex_entry: "vs_join",
            label: "GX line join pipeline",
        },
    );
    let disc_cap = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleList,
            vertex_entry: "vs_disc_cap",
            label: "GX line round cap pipeline",
        },
    );
    let disc_join = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleList,
            vertex_entry: "vs_disc_join",
            label: "GX line round join pipeline",
        },
    );
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(LineError::Pipeline(error.to_string()));
    }
    Ok(LinePipelines {
        bind_group_layout,
        segment,
        join,
        disc_cap,
        disc_join,
    })
}

struct PipelineSpec<'a> {
    format: wgpu::TextureFormat,
    sample_count: u32,
    topology: wgpu::PrimitiveTopology,
    vertex_entry: &'a str,
    label: &'a str,
}

fn create_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    spec: PipelineSpec<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(spec.vertex_entry),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: spec.topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: spec.sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: spec.format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::LineFramePlan;

    #[test]
    fn frame_plan_carries_generation_id() {
        assert_eq!(LineFramePlan::new(7).frame_id(), 7);
    }
}
