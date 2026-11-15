use std::ops::Range;

use crate::model::{Line2D, LineStyle, Revision};
use crate::render::core::memory::arena::{LineArena, LineLease};
use crate::render::core::memory::upload::{FrameUploads, UploadSource};

use super::LineError;
use super::dash::pipeline::DashLayouts;
use super::dash::resources::{DashState, DashUpdate, DashUpdateInput};
#[cfg(feature = "experimental-depth")]
use super::instanced::{InstancedLine, qualifies, srgb_to_linear};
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
#[cfg(feature = "experimental-depth")]
pub(crate) mod short_cache;

use buffers::LineBuffers;
pub(crate) use buffers::{
    create_bind_group, create_storage_buffer, create_uniform_buffer, grow_bytes,
    storage_buffer_limit,
};
#[cfg(feature = "experimental-depth")]
pub(crate) use encoding::finite_f32;
pub(crate) use encoding::{LineUniformInput, LineUniforms};
use encoding::{pack_points_into, pack_run_ids};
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
pub(crate) const POINT_ALIGN: u64 = crate::render::core::memory::arena::POINT_ALIGN;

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
    /// Run-id bytes the independent path recorded in this call.
    ///
    /// The arena path records these in [`LineResources::finish_legacy`] after
    /// the instanced decision, so its geometry update leaves this zero and the
    /// frame plan accounts for the bytes itself.
    #[allow(dead_code)]
    pub(crate) run_id_upload_bytes: u64,
    /// Uniform bytes the independent path recorded in this call.
    ///
    /// Same split as [`Self::run_id_upload_bytes`]: the arena path reports the
    /// count from the legacy pass.
    #[allow(dead_code)]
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
    /// Observation-only time spent inside `LinePreparer::prepare` for this
    /// line. The frame probe subtracts it from the per-line total to split the
    /// data scan from the resource bookkeeping.
    #[cfg(feature = "experimental-depth")]
    pub(crate) prepare_scan: std::time::Duration,
}

/// A prepared line whose per-artist writes are still unrecorded.
///
/// [`LineResources::update_geometry`] returns this so the frame can decide,
/// after the whole request set is prepared, which slots an instanced batch
/// draws. A slot the batch covers drops the pending write; every other slot
/// hands it back to [`LineResources::finish_legacy`].
pub(crate) struct PendingLineUpdate {
    pub(crate) update: LineUpdate,
    pub(crate) legacy: Option<LegacyLineWrite>,
}

/// The per-artist writes one arena line still owes the GPU this frame.
///
/// Only the inputs are carried. The run-id payload and the 80-byte uniform are
/// built inside [`LineResources::finish_legacy`], which the frame calls only for
/// slots its instanced batch does not draw. Building them here would charge
/// every line for work most frames discard.
pub(crate) struct LegacyLineWrite {
    lease: LineLease,
    /// Run ids to encode, present only when this frame must write them.
    run_ids: Option<RunIdPayload>,
    /// Uniform inputs, present only when this frame must write the uniform.
    uniforms: Option<LineUniformInput>,
    key: UniformKey,
}

/// Run-id encoding work deferred to the legacy pass.
///
/// The prepared line's runs are a slice that does not outlive the geometry
/// pass, so the runs are copied here. The copy is `runs`, not `points`: a
/// two-point line carries one run, and the payload is expanded from it only in
/// [`LineResources::finish_legacy`].
///
/// The copy reuses the buffer the previous frame left behind, so a steady-state
/// frame that keeps the write allocates nothing.
pub(crate) struct RunIdPayload {
    runs: Vec<Range<u32>>,
    point_count: u32,
}

impl RunIdPayload {
    /// Fill a reused payload buffer with this line's runs.
    ///
    /// `slot` is the per-line scratch the frame keeps between frames. It is
    /// cleared and refilled, so the allocation happens once per line, not once
    /// per frame.
    fn fill(slot: &mut Vec<Range<u32>>, runs: &[Range<u32>], point_count: u32) -> Self {
        slot.clear();
        slot.extend_from_slice(runs);
        Self {
            runs: std::mem::take(slot),
            point_count,
        }
    }
}

impl RunIdPayload {
    /// Expand the runs into one `u32` run id per point.
    ///
    /// Called only from [`LineResources::finish_legacy`], so a slot an
    /// instanced batch draws pays the copy of `runs` and nothing more.
    fn encode(self) -> Result<Vec<u8>, LineError> {
        let capacity = (self.point_count as usize)
            .checked_mul(RUN_ID_STRIDE_BYTES as usize)
            .ok_or(LineError::LimitExceeded {
                resource: "run id bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve(capacity)
            .map_err(|_| LineError::AllocationFailed)?;
        for (index, run) in self.runs.iter().enumerate() {
            let run_id = u32::try_from(index).map_err(|_| LineError::LimitExceeded {
                resource: "run ids",
                required: index as u64,
                limit: u64::from(u32::MAX),
            })?;
            for _ in run.start..run.end {
                bytes.extend_from_slice(&run_id.to_le_bytes());
            }
        }
        if bytes.len() != capacity {
            return Err(LineError::InvalidConfiguration {
                name: "run id coverage",
            });
        }
        Ok(bytes)
    }
}

/// One line's uniform range inside the shared arena uniform buffer.
///
/// The buffer handle is not carried here. Every arena line reads the same
/// uniform buffer, so the plan holds it once and a span is only an offset, a
/// length and a written flag. Cloning a `wgpu::Buffer` per line per frame was
/// two atomic bumps of the same handle.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct UniformSpan {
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
    #[cfg(feature = "experimental-depth")]
    short_encoding: Option<short_cache::ShortEncoding>,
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
    /// Reused point byte buffer for the geometry pass.
    ///
    /// A line re-encodes its points on every data change, and the encoding is
    /// the same size every frame a two-point line moves. Keeping the buffer on
    /// the resource turns that per-frame allocation into a per-frame copy.
    point_scratch: Vec<u8>,
    /// Reused buffer for the deferred run-id payload.
    ///
    /// The legacy write copies the prepared runs into a payload that outlives
    /// the geometry pass. Keeping the buffer on the resource turns that copy
    /// into a refill, so a frame that keeps the write allocates nothing.
    run_id_scratch: Vec<Range<u32>>,
    /// Whether the run-id bytes this line recorded reached the GPU.
    ///
    /// Kept apart from `resident_data_revision` because the point payload and
    /// the run-id payload travel in separate writes. A frame that drops only
    /// the run-id write must force exactly that write back, not the points.
    #[cfg(feature = "experimental-depth")]
    resident_run_ids: bool,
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
            #[cfg(feature = "experimental-depth")]
            short_encoding: None,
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
            point_scratch: Vec::new(),
            run_id_scratch: Vec::new(),
            #[cfg(feature = "experimental-depth")]
            resident_run_ids: false,
        }
    }

    /// Resource with no GPU handles, for store tests that only need identity.
    #[cfg(test)]
    pub(crate) fn detached_for_test(bind_group_layout: &wgpu::BindGroupLayout) -> Self {
        Self {
            preparer: LinePreparer::default(),
            #[cfg(feature = "experimental-depth")]
            short_encoding: None,
            bind_group_layout: bind_group_layout.clone(),
            dash_layouts: None,
            dash: None,
            buffers: None,
            arena_lease: None,
            arena_upload_generation: None,
            use_arena: true,
            uniform_key: None,
            resident_data_revision: None,
            buffer_epoch: 0,
            point_scratch: Vec::new(),
            run_id_scratch: Vec::new(),
            #[cfg(feature = "experimental-depth")]
            resident_run_ids: false,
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

    /// A shadow-mode change may discard an unflushed CPU payload. Require a
    /// fresh upload before treating this allocation as current again.
    pub(crate) fn invalidate_point_residency(&mut self) {
        self.resident_data_revision = None;
        self.arena_upload_generation = None;
    }

    /// Forget that this line's per-artist uniform and run ids reached the GPU.
    ///
    /// A frame that drops those writes because an instanced batch replaces them
    /// must not leave the line believing the GPU holds them. The next frame
    /// that draws the slot per artist compares `uniform_key` and the run-id
    /// residency against these fields, so clearing them forces the re-upload
    /// the legacy encoder needs.
    ///
    /// The point payload is deliberately not invalidated: the point buffer
    /// still holds the bytes the shadow recorded, and `arena_upload_generation`
    /// describes that buffer. Only the uniform and run-id residency is
    /// forgotten, which is exactly what the skip removed.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn invalidate_legacy_residency(&mut self) {
        self.uniform_key = None;
        self.resident_run_ids = false;
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn short_encoding(&self, revision: Revision) -> Option<short_cache::ShortEncoding> {
        self.short_encoding
            .as_ref()
            .filter(|encoding| encoding.revision == revision)
            .copied()
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn batch_source_current(&self, revision: Revision) -> bool {
        self.resident_data_revision == Some(revision)
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn remember_short(&mut self, encoding: short_cache::ShortEncoding) {
        self.short_encoding = Some(encoding);
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn batch_points_current(&self, revision: Revision, generation: u64) -> bool {
        self.buffers.is_none()
            && self.arena_lease.is_some()
            && self.resident_data_revision == Some(revision)
            && self.arena_upload_generation == Some(generation)
    }

    /// Limits the fused batch loop encodes with.
    ///
    /// The batch calls the same endpoint kernel the per-line path calls, so it
    /// must read the same limits.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn prepare_limits(&self) -> super::PrepareLimits {
        self.preparer.limits()
    }

    /// Take or grow this line's arena range for a batched write.
    ///
    /// A batched line keeps the same lease across frames when it still fits,
    /// exactly like the per-line path, so a steady-state frame allocates no
    /// arena range at all.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn reserve_batch_lease(
        &mut self,
        arena: &mut LineArena,
        frame_id: u64,
        need_points: u64,
    ) -> Result<LineLease, LineError> {
        if self.buffers.take().is_some() {
            self.arena_upload_generation = None;
        }
        let lease = match self.arena_lease {
            Some(lease) if lease.point_capacity >= need_points => lease,
            Some(lease) => {
                arena.release(frame_id, lease);
                let lease = arena.acquire(need_points)?;
                self.arena_lease = Some(lease);
                self.arena_upload_generation = None;
                lease
            }
            None => {
                let lease = arena.acquire(need_points)?;
                self.arena_lease = Some(lease);
                self.arena_upload_generation = None;
                lease
            }
        };
        Ok(lease)
    }

    /// Write one line's point bytes into the arena at its lease.
    ///
    /// Returns the bytes recorded. The write goes through the arena shadow when
    /// the frame merges point uploads, so a dense frame still emits one copy.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn write_batch_points(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        arena: &mut LineArena,
        lease: LineLease,
        payload: &[u8],
        data_revision: Revision,
    ) -> Result<u64, LineError> {
        if payload.is_empty() {
            return Ok(0);
        }
        if arena.merge_points() {
            arena.shadow_write(lease, payload)?;
        } else {
            uploads.write_sourced(
                queue,
                arena.points(),
                lease.point_offset * POINT_STRIDE_BYTES,
                payload,
                UploadSource::ArenaPoints,
            );
        }
        self.resident_data_revision = Some(data_revision);
        self.arena_upload_generation = Some(arena.generation());
        Ok(payload.len() as u64)
    }

    pub(crate) fn dash(&self) -> Option<&DashState> {
        self.dash.as_ref()
    }

    pub(crate) fn dash_mut(&mut self) -> Option<&mut DashState> {
        self.dash.as_mut()
    }

    /// Prepare one line's geometry and point payload, leaving the per-artist
    /// uniform and run ids unrecorded.
    ///
    /// The returned [`PendingLineUpdate`] carries everything the frame plan
    /// needs plus the values [`Self::finish_legacy`] needs to record the
    /// remaining writes. A frame that draws the slot through an instanced batch
    /// drops the pending update instead, and the line never pays for the
    /// writes it would not consume.
    ///
    /// `runs` is a scratch vector the caller owns. It is cleared and refilled
    /// with the prepared runs, and the returned update borrows it, so a dense
    /// frame copies no run ranges and allocates nothing here.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_geometry(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        arena: Option<&mut LineArena>,
        frame_id: u64,
        input: LineUpdateInput<'_>,
        runs: &mut Vec<Range<u32>>,
    ) -> Result<PendingLineUpdate, LineError> {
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
            #[cfg(feature = "experimental-depth")]
            {
                self.resident_run_ids = false;
            }
        }
        let resident_revision = self.resident_data_revision;
        #[cfg(feature = "experimental-depth")]
        let scan_at = std::time::Instant::now();
        let outcome = self.preparer.prepare(line, view)?;
        #[cfg(feature = "experimental-depth")]
        let scan_time = scan_at.elapsed();
        let prepared = outcome.prepared;
        let half_width = width_px * 0.5;
        let arc_segments = arc_segments_for_half_width(f64::from(half_width))?;
        let plan = LineResourcePlan::from_prepared_with(prepared, appearance, arc_segments)?;
        let mut plan = plan;
        let data_changed =
            outcome.data_changed || resident_revision != Some(prepared.data_revision());
        let scanned_points = outcome.scanned_points;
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
        // Run ids are packed by the legacy pass, which is the only consumer of
        // those bytes and which the frame skips for slots an instanced batch
        // draws. Packing them here would charge every line for a payload that
        // most frames discard. The independent path has no batch and always
        // writes them, so it packs now, while the prepared borrow is live.
        // The point bytes are encoded into the line's own scratch buffer, so a
        // frame that re-encodes the same point count allocates nothing. The
        // payload is only borrowed between here and the write below, which is
        // why the scratch can live on the resource.
        // The point bytes are encoded into the line's own scratch buffer, so a
        // frame that re-encodes the same point count allocates nothing. The
        // scratch is borrowed only at the write below, after every mutable
        // resource update, so the borrow cannot overlap them.
        let packs_points = needs_upload && point_count > 0;
        if packs_points {
            pack_points_into(prepared, &mut self.point_scratch)?;
        }
        // The run ranges are copied into the caller's scratch once, here, while
        // the prepared borrow is live. The copy is `runs`, not `points`: a
        // two-point line carries one range, and the run-id payload is expanded
        // from it only when the frame keeps that write.
        runs.clear();
        runs.extend_from_slice(prepared.runs());
        let independent_run_ids = if needs_upload && point_count > 0 && !self.use_arena {
            Some(pack_run_ids(prepared)?)
        } else {
            None
        };
        // The prepared borrow ends here; mutable resource updates follow.
        #[cfg(feature = "experimental-depth")]
        let instanced_candidate = self.use_arena
            && qualifies(
                prepared,
                appearance,
                input.dash.is_some(),
                line.style().color[3],
                width_px,
            );

        if point_count == 0 {
            self.dash = None;
            return Ok(PendingLineUpdate {
                update: LineUpdate {
                    runs: std::mem::take(runs),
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
                    #[cfg(feature = "experimental-depth")]
                    prepare_scan: scan_time,
                },
                legacy: None,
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
        let mut legacy = None;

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
                // The arena owns the merged upload for this frame. The line
                // only records its payload in the shadow, so the frame can
                // combine it with its neighbours into one copy.
                if arena.merge_points() {
                    arena.shadow_write(lease, &self.point_scratch)?;
                } else {
                    uploads.write_sourced(
                        queue,
                        arena.points(),
                        lease.point_offset * POINT_STRIDE_BYTES,
                        &self.point_scratch,
                        UploadSource::ArenaPoints,
                    );
                }
                point_upload_bytes = self.point_scratch.len() as u64;
                self.resident_data_revision = Some(data_revision);
                self.arena_upload_generation = Some(arena_generation);
            }
            // Run ids travel in their own write, so they follow their own
            // residency. A frame that skipped the write because an instanced
            // batch replaced it cleared `resident_run_ids`, which forces the
            // write back here before any per-artist encoder can read the slot.
            #[cfg(feature = "experimental-depth")]
            let run_ids_stale = reupload || !self.resident_run_ids;
            #[cfg(not(feature = "experimental-depth"))]
            let run_ids_stale = reupload;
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
            let uniform_stale = self.uniform_key != Some(key) || reupload;
            // The per-artist uniform is the line's own record of its current
            // state, so a frame that draws it per artist always writes it. A
            // frame that draws the line through an instanced batch reads the
            // descriptor instead, and that is where the upload is skipped. The
            // 80 bytes are built in `finish_legacy`, not here, so a skipped
            // slot never encodes them.
            let uniforms = uniform_stale.then_some(LineUniformInput {
                anchor_offset,
                scale,
                target,
                half_width,
                appearance,
                arc_segments,
                color_srgb: line.style().color,
                point_count: plan.point_count,
                point_base,
            });
            // The uniform slot this line will read if a per-artist encoder
            // draws it. Recorded whether or not the write is needed, because
            // a consumer that resolves the range needs the slot, not the bytes.
            // The frame plan uses `written` to name the write an instanced
            // batch replaces, so the range is recorded for every arena line.
            #[cfg(feature = "experimental-depth")]
            {
                arena_uniform_span = Some(UniformSpan {
                    offset: u64::from(LineArena::uniform_offset(lease.uniform_slot)),
                    len: UNIFORM_BYTES,
                    written: uniform_stale,
                });
            }
            legacy = Some(LegacyLineWrite {
                lease,
                run_ids: run_ids_stale.then(|| {
                    RunIdPayload::fill(
                        &mut self.run_id_scratch,
                        runs,
                        u32::try_from(point_count).unwrap_or(u32::MAX),
                    )
                }),
                uniforms,
                key,
            });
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
                #[cfg(feature = "experimental-depth")]
                {
                    self.resident_run_ids = false;
                }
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
                    &self.point_scratch,
                    UploadSource::LinePoints,
                );
                let run_upload = independent_run_ids.unwrap_or_default();
                uploads.write_sourced(
                    queue,
                    &buffers.run_ids,
                    0,
                    &run_upload,
                    UploadSource::LineRunIds,
                );
                point_upload_bytes = self.point_scratch.len() as u64;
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
            let uniform_stale = self.uniform_key != Some(key);
            if uniform_stale {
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
                    runs,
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

        Ok(PendingLineUpdate {
            update: LineUpdate {
                runs: std::mem::take(runs),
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
                #[cfg(feature = "experimental-depth")]
                prepare_scan: scan_time,
            },
            legacy,
        })
    }

    /// Record the per-artist uniform and run-id writes for one prepared line.
    ///
    /// The frame calls this for every slot its instanced batch does not draw.
    /// A slot the batch covers keeps its geometry and point payload, which the
    /// batch reads, and never records the two writes it would not consume.
    /// Returns the run-id and uniform byte counts the frame's stats need.
    #[allow(unused_variables)]
    pub(crate) fn finish_legacy(
        &mut self,
        queue: &wgpu::Queue,
        legacy: LegacyLineWrite,
        uploads: &mut FrameUploads,
        arena: Option<&mut LineArena>,
    ) -> Result<(u64, u64), LineError> {
        let arena = arena.ok_or(LineError::InvalidConfiguration { name: "line arena" })?;
        let lease = legacy.lease;
        let mut run_id_bytes = 0_u64;
        let mut uniform_bytes = 0_u64;
        if let Some(payload) = legacy.run_ids {
            let run_ids = payload.encode()?;
            uploads.write_sourced(
                queue,
                arena.run_ids(),
                lease.point_offset * RUN_ID_STRIDE_BYTES,
                &run_ids,
                UploadSource::ArenaRunIds,
            );
            run_id_bytes = run_ids.len() as u64;
            #[cfg(feature = "experimental-depth")]
            {
                self.resident_run_ids = true;
            }
        }
        if let Some(input) = legacy.uniforms {
            let bytes = LineUniforms::new(input)?.to_bytes();
            arena.note_uniform_write(lease.uniform_slot, &bytes);
            uploads.write_sourced(
                queue,
                arena.uniforms(),
                u64::from(LineArena::uniform_offset(lease.uniform_slot)),
                &bytes,
                UploadSource::Uniform,
            );
            self.uniform_key = Some(legacy.key);
            uniform_bytes = UNIFORM_BYTES;
        }
        Ok((run_id_bytes, uniform_bytes))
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
