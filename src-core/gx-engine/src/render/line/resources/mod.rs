use std::ops::Range;

use crate::model::{Line2D, LineStyle, Revision};
use crate::render::buffer_arena::{LineArena, LineLease};
use crate::render::upload::{FrameUploads, UploadSource};

use super::LineError;
use super::dash::pipeline::DashLayouts;
use super::dash::resources::{DashState, DashUpdate, DashUpdateInput};
#[cfg(feature = "experimental-depth")]
use super::instanced::{InstancedLine, legacy_reason, srgb_to_linear};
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
///
/// 64 bytes of transform/style fields plus `point_base` at offset 64. The
/// arena path writes this block into a 256-byte slot of the shared uniform
/// buffer; the independent path keeps one buffer per line.
pub const UNIFORM_BYTES: u64 = 80;

const MIN_BUFFER_BYTES: u64 = 256;

/// Point-count granularity of one arena allocation.
///
/// The arena rounds every lease up to this many points, so the frame's
/// pre-reservation must use the same granularity to be an exact upper bound.
pub(crate) const POINT_ALIGN: u64 = crate::render::buffer_arena::POINT_ALIGN;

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
    /// Per-artist values for the instanced short-line fast path, when the
    /// prepared line qualifies.
    #[cfg(feature = "experimental-depth")]
    pub(crate) instanced: Option<InstancedLine>,
    /// Where this line's per-artist uniform lives, when it holds an arena slot.
    ///
    /// Recorded for every arena line, whatever the instanced decision, because
    /// the range is what a consumer reads if the per-artist encoder draws it.
    #[cfg(feature = "experimental-depth")]
    pub(crate) uniform_span: Option<UniformSpan>,
}

/// One line's uniform range inside the shared arena uniform buffer.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone)]
pub(crate) struct UniformSpan {
    /// Buffer the range belongs to.
    pub(crate) target: wgpu::Buffer,
    /// Byte offset of the 80-byte uniform.
    pub(crate) offset: u64,
    /// Bytes the range covers.
    pub(crate) len: u64,
    /// Whether this frame wrote the range.
    pub(crate) written: bool,
}

/// How one line's stroke pass binds its storage.
///
/// The independent path keeps one bind group per line. The arena path binds the
/// shared arena bind group and selects this line's uniform slot with a dynamic
/// offset.
pub(crate) enum LineBinding<'a> {
    Independent(&'a wgpu::BindGroup),
    Arena { uniform_offset: u32 },
}

/// Resident GPU state for one line.
///
/// In independent mode the point buffer and run-id buffer are written only when
/// the committed data revision changes or capacity grows; view, style and
/// target-size changes only update the 80-byte uniform.
///
/// In arena mode the line holds a [`LineLease`] instead of its own buffers. The
/// arena generation is recorded after each upload: a generation change means
/// the arena recreated its buffers and the line must re-upload even when its own
/// data revision did not change.
pub(crate) struct LineResources {
    preparer: LinePreparer,
    bind_group_layout: wgpu::BindGroupLayout,
    dash_layouts: Option<DashLayouts>,
    dash: Option<DashState>,
    buffers: Option<LineBuffers>,
    arena_lease: Option<LineLease>,
    arena_upload_generation: Option<u64>,
    use_arena: bool,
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
    pub(crate) fn new(bind_group_layout: &wgpu::BindGroupLayout, use_arena: bool) -> Self {
        Self {
            preparer: LinePreparer::default(),
            bind_group_layout: bind_group_layout.clone(),
            dash_layouts: None,
            dash: None,
            buffers: None,
            arena_lease: None,
            arena_upload_generation: None,
            use_arena,
            uniform_key: None,
            resident_data_revision: None,
            buffer_epoch: 0,
        }
    }

    /// Binding this line's stroke pass must use.
    pub(crate) fn binding(&self) -> Option<LineBinding<'_>> {
        if let Some(lease) = self.arena_lease {
            return Some(LineBinding::Arena {
                uniform_offset: LineArena::uniform_offset(lease.uniform_slot),
            });
        }
        self.buffers
            .as_ref()
            .map(|buffers| LineBinding::Independent(&buffers.bind_group))
    }

    /// Point capacity of the current arena range, if the line holds one.
    ///
    /// Prepare uses this to reserve exactly the ranges that this frame will
    /// bump-allocate, instead of reserving for every request.
    pub(crate) fn arena_lease_capacity(&self) -> Option<u64> {
        self.arena_lease.map(|lease| lease.point_capacity)
    }

    /// Give up the arena range, if any. Called when the line is removed.
    pub(crate) fn release_arena(&mut self, arena: &mut LineArena, frame_id: u64) {
        if let Some(lease) = self.arena_lease.take() {
            arena.release(frame_id, lease);
        }
        self.arena_upload_generation = None;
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
        arena: Option<&mut LineArena>,
        frame_id: u64,
        input: LineUpdateInput<'_>,
    ) -> Result<LineUpdate, LineError> {
        let line = input.line;
        let view = input.view;
        let appearance = input.appearance;
        let width_px = input.width_px;
        let target = input.target;
        // Storage identity is independent of the model revision. A backend
        // migration starts with no resident data or uniforms in the new buffers.
        let wants_arena = self.use_arena && input.dash.is_none();
        if (wants_arena && self.buffers.is_some()) || (!wants_arena && self.arena_lease.is_some()) {
            self.resident_data_revision = None;
            self.uniform_key = None;
            self.arena_upload_generation = None;
        }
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
        // A generation change means the arena recreated its buffers, so the
        // line must re-upload even when its own data revision did not change.
        let arena_generation = arena.as_ref().map(|arena| arena.generation());
        let arena_stale = match (self.use_arena, arena_generation) {
            (true, Some(generation)) => self.arena_upload_generation != Some(generation),
            _ => false,
        };
        let needs_upload = data_changed || arena_stale;
        let (point_upload, run_upload) = if needs_upload && point_count > 0 {
            (pack_points(prepared)?, pack_run_ids(prepared)?)
        } else {
            (Vec::new(), Vec::new())
        };
        // The prepared borrow ends here; mutable resource updates follow.
        #[cfg(feature = "experimental-depth")]
        let instanced_candidate = self.use_arena
            && legacy_reason(
                prepared,
                appearance,
                input.dash.is_some(),
                line.style().color[3],
                width_px,
            )
            .is_none();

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
                #[cfg(feature = "experimental-depth")]
                instanced: None,
                #[cfg(feature = "experimental-depth")]
                uniform_span: None,
            });
        }

        let mut buffer_creations = 0_u32;
        let mut point_upload_bytes = 0_u64;
        let mut run_id_upload_bytes = 0_u64;
        let mut uniform_upload_bytes = 0_u64;
        #[allow(unused_assignments)]
        let mut point_base = 0_u32;
        #[cfg(feature = "experimental-depth")]
        let mut arena_uniform_span: Option<UniformSpan> = None;

        if self.use_arena && input.dash.is_none() {
            let arena = arena.ok_or(LineError::InvalidConfiguration { name: "line arena" })?;
            // The arena owns the storage; drop any independent buffers left
            // over from a previous frame.
            self.buffers = None;
            let need = u64::from(plan.point_count);
            let lease = match self.arena_lease {
                Some(lease) if lease.point_capacity >= need => lease,
                Some(lease) => {
                    arena.release(frame_id, lease);
                    let lease = arena.acquire(need)?;
                    self.arena_lease = Some(lease);
                    lease
                }
                None => {
                    let lease = arena.acquire(need)?;
                    self.arena_lease = Some(lease);
                    lease
                }
            };
            // A growth replaces the buffers without copying, so the generation
            // changes and every line must re-upload into the new buffers.
            let arena_generation = arena.generation();
            let reupload = data_changed || self.arena_upload_generation != Some(arena_generation);
            if reupload {
                uploads.write_sourced(
                    queue,
                    arena.points(),
                    lease.point_offset * POINT_STRIDE_BYTES,
                    &point_upload,
                    UploadSource::ArenaPoints,
                );
                uploads.write_sourced(
                    queue,
                    arena.run_ids(),
                    lease.point_offset * RUN_ID_STRIDE_BYTES,
                    &run_upload,
                    UploadSource::ArenaRunIds,
                );
                point_upload_bytes = point_upload.len() as u64;
                run_id_upload_bytes = run_upload.len() as u64;
                self.resident_data_revision = Some(data_revision);
                self.arena_upload_generation = Some(arena_generation);
            }
            point_base =
                u32::try_from(lease.point_offset).map_err(|_| LineError::LimitExceeded {
                    resource: "arena point base",
                    required: lease.point_offset,
                    limit: u64::from(u32::MAX),
                })?;

            let key = UniformKey {
                data: data_revision,
                style: line.style(),
                view: *view,
                appearance,
                width: target.width,
                height: target.height,
            };
            if self.uniform_key != Some(key) || reupload {
                let uniforms = LineUniforms::new(LineUniformInput {
                    anchor_offset,
                    scale,
                    target,
                    half_width,
                    appearance,
                    arc_segments,
                    color_srgb: line.style().color,
                    point_count: plan.point_count,
                    point_base,
                })?;
                let bytes = uniforms.to_bytes();
                arena.note_uniform_write(lease.uniform_slot, &bytes);
                uploads.write_sourced(
                    queue,
                    arena.uniforms(),
                    u64::from(LineArena::uniform_offset(lease.uniform_slot)),
                    &bytes,
                    UploadSource::Uniform,
                );
                self.uniform_key = Some(key);
                uniform_upload_bytes = UNIFORM_BYTES;
            }
            // The uniform slot this line will read if a per-artist encoder
            // draws it. Recorded whether or not the write was needed, because
            // a consumer that resolves the range needs the slot, not the bytes.
            #[cfg(feature = "experimental-depth")]
            if uploads.is_tracing() {
                arena_uniform_span = Some(UniformSpan {
                    target: arena.uniforms().clone(),
                    offset: u64::from(LineArena::uniform_offset(lease.uniform_slot)),
                    len: UNIFORM_BYTES,
                    written: uniform_upload_bytes == UNIFORM_BYTES,
                });
            }
        } else {
            // Independent path: one point buffer, one run-id buffer and one
            // uniform buffer per line.
            if self.arena_lease.is_some() {
                if let Some(arena) = arena {
                    if let Some(lease) = self.arena_lease.take() {
                        arena.release(frame_id, lease);
                    }
                } else {
                    self.arena_lease = None;
                }
                self.arena_upload_generation = None;
            }
            if self.buffers.is_none()
                || self.buffers.as_ref().is_some_and(|buffers| {
                    buffers.point_capacity_bytes < plan.point_bytes
                        || buffers.run_id_capacity_bytes < plan.run_id_bytes
                })
            {
                buffer_creations +=
                    self.ensure_buffers(device, plan.point_bytes, plan.run_id_bytes)?;
            }
            if data_changed {
                let buffers = self
                    .buffers
                    .as_ref()
                    .ok_or(LineError::InvalidConfiguration {
                        name: "line buffers",
                    })?;
                uploads.write_sourced(
                    queue,
                    &buffers.points,
                    0,
                    &point_upload,
                    UploadSource::LinePoints,
                );
                uploads.write_sourced(
                    queue,
                    &buffers.run_ids,
                    0,
                    &run_upload,
                    UploadSource::LineRunIds,
                );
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
                    point_base: 0,
                })?;
                uploads.write(queue, &buffers.uniform, 0, &uniforms.to_bytes());
                self.uniform_key = Some(key);
                uniform_upload_bytes = UNIFORM_BYTES;
            }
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

        #[cfg(feature = "experimental-depth")]
        let instanced = instanced_candidate.then(|| InstancedLine {
            point_base,
            anchor_offset,
            scale,
            half_width,
            color_linear: [
                srgb_to_linear(line.style().color[0]),
                srgb_to_linear(line.style().color[1]),
                srgb_to_linear(line.style().color[2]),
                line.style().color[3],
            ],
        });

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
            #[cfg(feature = "experimental-depth")]
            instanced,
            #[cfg(feature = "experimental-depth")]
            uniform_span: arena_uniform_span,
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
