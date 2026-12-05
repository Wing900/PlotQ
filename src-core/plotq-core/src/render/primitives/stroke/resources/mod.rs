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

#[cfg(feature = "experimental-depth")]
mod batch;
mod buffers;
mod encoding;
mod legacy;
mod plan;
#[cfg(feature = "experimental-depth")]
pub(crate) mod short_cache;
mod update;

use buffers::LineBuffers;
pub(crate) use buffers::{
    create_bind_group, create_storage_buffer, grow_bytes, storage_buffer_limit,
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
    pub(crate) prepare_scan: crate::render::core::clock::Duration,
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
    pub(crate) fn dash(&self) -> Option<&DashState> {
        self.dash.as_ref()
    }

    pub(crate) fn dash_mut(&mut self) -> Option<&mut DashState> {
        self.dash.as_mut()
    }
}
