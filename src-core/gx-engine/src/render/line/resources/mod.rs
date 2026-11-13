use std::ops::Range;

use crate::model::{Line2D, LineStyle, Revision};
use crate::render::upload::FrameUploads;

use super::LineError;
use super::dash::pipeline::DashLayouts;
use super::dash::resources::{DashState, DashUpdate, DashUpdateInput};
use super::pipeline::LineTargetInfo;
use super::prepare::{LinePreparer, LineView, PreparedLine};
use super::round_geometry::{
    MAX_ARC_SEGMENTS, MIN_ARC_SEGMENTS, arc_segments_for_half_width, cap_vertex_stride,
    join_vertex_stride,
};
use super::{LineAppearance, LineCap, LineDash, LineJoin};

mod buffers;
mod encoding;
mod plan;
use buffers::LineBuffers;
pub(crate) use buffers::{
    create_bind_group, create_storage_buffer, create_uniform_buffer, grow_bytes,
    storage_buffer_limit,
};
pub(crate) use encoding::{LineUniformInput, LineUniforms};
use encoding::{pack_points, pack_run_ids};
pub use plan::LineResourcePlan;

/// Byte stride of one anchor-local `vec2<f32>` point.
pub const POINT_STRIDE_BYTES: u64 = 8;

/// Byte stride of one run id.
pub const RUN_ID_STRIDE_BYTES: u64 = 4;

/// Virtual vertices per node in one triangle-strip pass.
pub const VERTICES_PER_NODE: u64 = 6;

/// Uniform buffer size including explicit padding.
pub const UNIFORM_BYTES: u64 = 64;

const MIN_BUFFER_BYTES: u64 = 256;

/// Inputs for one resident-line update.
pub(crate) struct LineUpdateInput<'a> {
    pub(crate) line: &'a Line2D,
    pub(crate) view: &'a LineView,
    pub(crate) appearance: LineAppearance,
    pub(crate) dash: Option<LineDash>,
    pub(crate) dash_layouts: Option<&'a DashLayouts>,
    pub(crate) width_px: f32,
    pub(crate) target: LineTargetInfo,
}

/// CPU/GPU work reported by one prepare call.
#[derive(Debug)]
pub(crate) struct LineUpdate {
    pub(crate) runs: Vec<Range<u32>>,
    pub(crate) plan: LineResourcePlan,
    pub(crate) appearance: LineAppearance,
    pub(crate) arc_segments: u32,
    pub(crate) point_upload_bytes: u64,
    pub(crate) run_id_upload_bytes: u64,
    pub(crate) uniform_upload_bytes: u64,
    pub(crate) buffer_creations: u32,
    pub(crate) scanned_points: usize,
    pub(crate) dash: Option<DashUpdate>,
}

/// Resident GPU state for one line.
///
/// The point buffer and run-id buffer are written only when the committed data
/// revision changes or capacity grows. View, style and target-size changes only
/// update the 64-byte uniform.
pub(crate) struct LineResources {
    preparer: LinePreparer,
    bind_group_layout: wgpu::BindGroupLayout,
    dash_layouts: Option<DashLayouts>,
    dash: Option<DashState>,
    buffers: Option<LineBuffers>,
    uniform_key: Option<UniformKey>,
    resident_data_revision: Option<Revision>,
    buffer_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct UniformKey {
    data: Revision,
    style: LineStyle,
    view: LineView,
    appearance: LineAppearance,
    width: u32,
    height: u32,
}

impl LineResources {
    pub(crate) fn new(bind_group_layout: &wgpu::BindGroupLayout) -> Self {
        Self {
            preparer: LinePreparer::default(),
            bind_group_layout: bind_group_layout.clone(),
            dash_layouts: None,
            dash: None,
            buffers: None,
            uniform_key: None,
            resident_data_revision: None,
            buffer_epoch: 0,
        }
    }

    pub(crate) fn bind_group(&self) -> Option<&wgpu::BindGroup> {
        self.buffers.as_ref().map(|buffers| &buffers.bind_group)
    }

    pub(crate) fn dash(&self) -> Option<&DashState> {
        self.dash.as_ref()
    }

    pub(crate) fn dash_mut(&mut self) -> Option<&mut DashState> {
        self.dash.as_mut()
    }

    pub(crate) fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        input: LineUpdateInput<'_>,
    ) -> Result<LineUpdate, LineError> {
        let line = input.line;
        let view = input.view;
        let appearance = input.appearance;
        let width_px = input.width_px;
        let target = input.target;
        let resident_revision = self.resident_data_revision;
        let outcome = self.preparer.prepare(line, view)?;
        let prepared = outcome.prepared;
        let half_width = width_px * 0.5;
        let arc_segments = arc_segments_for_half_width(f64::from(half_width))?;
        let plan = LineResourcePlan::from_prepared_with(prepared, appearance, arc_segments)?;
        let mut plan = plan;
        let data_changed =
            outcome.data_changed || resident_revision != Some(prepared.data_revision());
        let scanned_points = outcome.scanned_points;
        let runs = prepared.runs().to_vec();
        let point_count = prepared.point_count();
        let anchor = prepared.anchor();
        let data_total_length = prepared.data_total_length();
        let anchor_offset = view.anchor_offset(anchor);
        let scale = view.scale();
        let data_revision = prepared.data_revision();
        let limit = storage_buffer_limit(device);
        if plan.point_bytes > limit || plan.run_id_bytes > limit {
            return Err(LineError::LimitExceeded {
                resource: "storage buffer bytes",
                required: plan.point_bytes.max(plan.run_id_bytes),
                limit,
            });
        }
        let (point_upload, run_upload) = if data_changed && point_count > 0 {
            (pack_points(prepared)?, pack_run_ids(prepared)?)
        } else {
            (Vec::new(), Vec::new())
        };
        // The prepared borrow ends here; mutable resource updates follow.

        if point_count == 0 {
            self.dash = None;
            return Ok(LineUpdate {
                runs,
                plan,
                appearance,
                arc_segments,
                point_upload_bytes: 0,
                run_id_upload_bytes: 0,
                uniform_upload_bytes: 0,
                buffer_creations: 0,
                scanned_points,
                dash: None,
            });
        }

        let mut buffer_creations = 0;
        if self.buffers.is_none()
            || self.buffers.as_ref().is_some_and(|buffers| {
                buffers.point_capacity_bytes < plan.point_bytes
                    || buffers.run_id_capacity_bytes < plan.run_id_bytes
            })
        {
            buffer_creations += self.ensure_buffers(device, plan.point_bytes, plan.run_id_bytes)?;
        }

        let mut point_upload_bytes = 0;
        let mut run_id_upload_bytes = 0;
        if data_changed {
            let buffers = self
                .buffers
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line buffers",
                })?;
            uploads.write(queue, &buffers.points, 0, &point_upload);
            uploads.write(queue, &buffers.run_ids, 0, &run_upload);
            point_upload_bytes = point_upload.len() as u64;
            run_id_upload_bytes = run_upload.len() as u64;
            self.resident_data_revision = Some(data_revision);
        }

        let key = UniformKey {
            data: data_revision,
            style: line.style(),
            view: *view,
            appearance,
            width: target.width,
            height: target.height,
        };
        let mut uniform_upload_bytes = 0;
        if self.uniform_key != Some(key) {
            let buffers = self
                .buffers
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line uniform buffer",
                })?;
            let uniforms = LineUniforms::new(LineUniformInput {
                anchor_offset,
                scale,
                target,
                half_width,
                appearance,
                arc_segments,
                color_srgb: line.style().color,
                point_count: plan.point_count,
            })?;
            uploads.write(queue, &buffers.uniform, 0, &uniforms.to_bytes());
            self.uniform_key = Some(key);
            uniform_upload_bytes = UNIFORM_BYTES;
        }

        let dash_update = if let Some(dash) = input.dash {
            let layouts = input
                .dash_layouts
                .cloned()
                .or_else(|| self.dash_layouts.clone())
                .ok_or(LineError::InvalidConfiguration {
                    name: "dash layouts",
                })?;
            if self.dash_layouts.is_none() {
                self.dash_layouts = Some(layouts.clone());
            }
            if self.dash.is_none() {
                self.dash = Some(DashState::new(layouts));
            }
            let buffers = self
                .buffers
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "line buffers",
                })?;
            let points = buffers.points.clone();
            let run_ids = buffers.run_ids.clone();
            let state = self
                .dash
                .as_mut()
                .ok_or(LineError::InvalidConfiguration { name: "dash state" })?;
            let update = state.update(
                device,
                queue,
                uploads,
                DashUpdateInput {
                    dash,
                    view: *view,
                    width_points: line.style().width_points,
                    width_px,
                    target,
                    points: &points,
                    run_ids: &run_ids,
                    point_count,
                    runs: &runs,
                    data_revision,
                    anchor,
                    data_total_length,
                    point_buffer_epoch: self.buffer_epoch,
                    color_srgb: line.style().color,
                },
            )?;
            Some(update)
        } else {
            self.dash = None;
            None
        };
        if let Some(dash) = dash_update {
            // Dash geometry is generated on the GPU. The solid strip counters
            // do not describe it; report one indirect draw and the checked
            // vertex capacity instead.
            plan.segment_vertex_count = 0;
            plan.join_vertex_count = 0;
            plan.disc_vertex_count = 0;
            plan.disc_draw_calls = 0;
            plan.total_vertex_count = 0;
            plan.draw_calls = 1;
            plan.dash_vertex_bound = dash.vertex_bound;
            buffer_creations += dash.buffer_creations;
        }

        Ok(LineUpdate {
            runs,
            plan,
            appearance,
            arc_segments,
            point_upload_bytes,
            run_id_upload_bytes,
            uniform_upload_bytes,
            buffer_creations,
            scanned_points,
            dash: dash_update,
        })
    }

    fn ensure_buffers(
        &mut self,
        device: &wgpu::Device,
        point_bytes: u64,
        run_id_bytes: u64,
    ) -> Result<u32, LineError> {
        let limit = storage_buffer_limit(device);
        let point_capacity = grow_bytes(point_bytes, limit)?;
        let run_capacity = grow_bytes(run_id_bytes, limit)?;
        let points = create_storage_buffer(device, "GX line points", point_capacity);
        let run_ids = create_storage_buffer(device, "GX line run ids", run_capacity);
        let uniform = self
            .buffers
            .as_ref()
            .map(|buffers| buffers.uniform.clone())
            .unwrap_or_else(|| create_uniform_buffer(device));
        let bind_group =
            create_bind_group(device, &self.bind_group_layout, &points, &run_ids, &uniform);
        self.buffers = Some(LineBuffers {
            points,
            run_ids,
            uniform,
            bind_group,
            point_capacity_bytes: point_capacity,
            run_id_capacity_bytes: run_capacity,
        });
        self.buffer_epoch = self.buffer_epoch.wrapping_add(1);
        Ok(1)
    }
}
