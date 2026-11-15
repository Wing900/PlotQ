//! Prepared frame state: ordered slots, typed targets, clips and draw stats.
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "experimental-depth")]
use std::time::Duration;

use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorAction};
use crate::draw::frame::{FrameError, FramePlan};
use crate::model::{LineId, PathId};

#[cfg(feature = "experimental-depth")]
use super::LineAppearance;
use super::curve::CurveUpdate;
use super::instanced::LineInstancing;
#[cfg(feature = "experimental-depth")]
use super::instanced::{InstanceDescriptor, InstancedLine};
use super::pipeline::LineTargetInfo;
use super::renderer::check_frame_id;
use super::resources::LineUpdate;
#[cfg(feature = "experimental-depth")]
use super::resources::UniformSpan;
use super::{LineCap, LineError, LineJoin};

/// Process-local identity of one [`super::LineRenderer`].
///
/// The value is a monotonic counter assigned when the renderer is created. It
/// is stored by value and never derived from an object address, so moving the
/// renderer cannot change its identity. Two renderers in one process therefore
/// differ even when their frame id and target size are equal.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineRendererInstance(u64);

static NEXT_LINE_RENDERER_INSTANCE: AtomicU64 = AtomicU64::new(1);

impl LineRendererInstance {
    pub(super) fn allocate() -> Self {
        Self(NEXT_LINE_RENDERER_INSTANCE.fetch_add(1, Ordering::Relaxed))
    }

    #[cfg(test)]
    pub(super) const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

impl fmt::Debug for LineRendererInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("LineRendererInstance")
            .field(&self.0)
            .finish()
    }
}

impl fmt::Display for LineRendererInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line-renderer#{}", self.0)
    }
}

/// Alpha policy a prepared frame was validated under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameAlphaMode {
    /// Product entry: every visible style alpha must be exactly `1.0`.
    Opaque,
    /// Explicit coverage/composite entry: finite alpha in `0..=1`.
    Experimental,
}

/// Observation-only split of one prepare call.
///
/// Every field is a duration the probe measured around a stage prepare already
/// performs, so the stages are disjoint and their sum is the prepare call. A
/// frame with no probe attached reports zeros and pays only the cost of the
/// stage boundaries that already exist.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PrepareProbe {
    /// Frame metadata validation, slot planning and request preflight.
    pub validate: Duration,
    /// Arena reserve pre-pass: one residency lookup per request.
    pub reserve: Duration,
    /// Per-request geometry: prepare cache, O(N) scan, f32 encode, packing.
    pub geometry: Duration,
    /// The part of `geometry` spent inside `LinePreparer::prepare`: the data
    /// revision check, the O(N) scan and the f32 encoding. Observation only.
    pub geometry_scan: Duration,
    /// The part of `geometry` spent in `LineResources::update_geometry`:
    /// resource plan, uniform key, lease, shadow write and the legacy payload.
    /// Observation only.
    pub geometry_bookkeeping: Duration,

    /// Instanced decision, descriptor build and residency invalidation.
    pub instances: Duration,
    /// Per-artist uniform and run-id writes a batch did not replace.
    pub legacy: Duration,
    /// Descriptor upload and merged point span emission.
    pub upload: Duration,
    /// Byte accounting and plan finalization.
    pub finish: Duration,
}

/// One arena line's uniform range, resolved against the plan's buffer.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct UniformRange<'a> {
    /// Buffer the range belongs to.
    pub(crate) target: &'a wgpu::Buffer,
    /// The range itself.
    pub(crate) span: &'a UniformSpan,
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
    /// Draw calls planned by prepare for prepared items, before per-slot clip.
    ///
    /// This is the historical benchmark quantity and keeps its value. It
    /// includes items whose slot is later skipped by an `Empty` clip. Use
    /// [`LineEncodeStats::draws_emitted`] for draws actually encoded.
    pub draw_calls: u32,
    /// Point bytes uploaded during this prepare call.
    pub point_upload_bytes: u64,
    /// Run-id bytes uploaded during this prepare call.
    pub run_id_upload_bytes: u64,
    /// Uniform bytes written during this prepare call.
    pub uniform_upload_bytes: u64,
    /// Non-empty upload writes recorded during this prepare call, across the
    /// line, dash and curve paths. This is the real call count: an upload with
    /// an empty byte slice records no span and is not counted.
    pub upload_calls: u64,
    /// `copy_buffer_to_buffer` commands encoded for this prepare call's uploads.
    /// A staged flush encodes one copy per recorded span; a direct fallback
    /// encodes none.
    pub copy_commands: u64,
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
    /// Point spans emitted by merged point uploads this prepare call.
    ///
    /// Zero when merged points are off. When on, this is the number of point
    /// copies the arena issued for the whole frame; one means every dirty byte
    /// merged into a single span.
    pub merged_point_spans: u64,
    /// Bytes that stayed in a separate span because an unowned gap split it.
    /// Reported so a frame that needs more than one copy explains itself.
    pub merged_point_gap_bytes: u64,
    /// Bytes this frame asked to change, summed over points, run ids and
    /// uniforms. This is the payload the frame actually needed.
    pub requested_bytes: u64,
    /// Bytes the flush would copy if every recorded span were submitted.
    ///
    /// This is what the frame costs today: the requested bytes plus every byte
    /// a merge pulled in between two dirty windows.
    pub uploaded_bytes: u64,
    /// Bytes an instanced batch makes unnecessary this frame.
    ///
    /// A nonzero value proves the legacy skip actually removed work, and its
    /// size is what the skip saved.
    pub skipped_bytes: u64,
}

/// Geometry kind of one prepared frame slot.
///
/// This is the line route's own classification. A caller that schedules the
/// resident geometry through another route maps it there instead of re-deriving
/// it from the request list, where dash and curve requests are easy to confuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSlotKind {
    /// Solid polyline runs and their joins/caps.
    Line,
    /// GPU dash tessellation output.
    Dash,
    /// Flattened `Path2D` stroke.
    Curve,
}

/// Compute work observed by one [`super::LineRenderer::encode_compute_tracked`]
/// call.
///
/// Curve and dash modules own the exact pass and dispatch counts; this revision
/// exposes call-level counters only. Uploads stay in [`LineDrawStats`] and are
/// reported regardless of any later clip decision.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineComputeStats {
    /// Prepared curves handed to the compute encoder, including fully cached
    /// curves whose encoder may issue no pass.
    pub curve_compute_calls: u32,
    /// Curves whose flatten expansion was pending at prepare time and therefore
    /// encoded the expansion pass now.
    pub curve_expansion_compute_calls: u32,
    /// Dash resources whose compute encoder reported at least one encoded pass.
    pub dash_compute_calls: u32,
}

/// Actual work encoded by one [`super::LineRenderer::encode_tracked`] call.
///
/// Counts describe emitted calls, not prepared costs. An `Empty`-clipped slot
/// adds nothing to any draw count and never sets a scissor. Prepared work that
/// a later clip skips stays visible in [`LineDrawStats`] and in
/// [`Self::slots_prepared`] / [`Self::slots_prepared_skipped_empty_clip`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineEncodeStats {
    /// Ordered slots visited by the encoder.
    pub slots_total: u64,
    /// Slots that hold a prepared line or curve item, regardless of clip.
    pub slots_prepared: u64,
    /// Slots that encoded their prepared item (prepared and not `Empty`).
    pub slots_drawn: u64,
    /// Prepared slots skipped by an `Empty` clip.
    pub slots_prepared_skipped_empty_clip: u64,
    /// Non-`Empty` slots with no prepared item (hidden, zero width or no run).
    pub slots_unprepared: u64,
    /// Every slot skipped by an `Empty` clip. Overlaps the prepared-skipped
    /// count and includes unprepared slots.
    pub slots_skipped_empty_clip: u64,
    /// `set_scissor_rect` calls, including full-target restores.
    pub scissor_sets: u64,
    /// Non-indexed `draw` calls for solid line strips and discs.
    pub line_draws: u64,
    /// `draw_indirect` calls for curve paths.
    pub curve_draws: u64,
    /// `draw_indirect` calls for dash lines.
    pub dash_draws: u64,
    /// `curve_draws + dash_draws`.
    pub indirect_draws: u64,
    /// `line_draws + curve_draws + dash_draws`.
    pub draws_emitted: u64,
}

impl LineEncodeStats {
    /// Accumulate another encode pass over the same plan (diagnostic repeats).
    pub(crate) fn add(&mut self, other: &Self) {
        self.slots_total = self.slots_total.saturating_add(other.slots_total);
        self.slots_prepared = self.slots_prepared.saturating_add(other.slots_prepared);
        self.slots_drawn = self.slots_drawn.saturating_add(other.slots_drawn);
        self.slots_prepared_skipped_empty_clip = self
            .slots_prepared_skipped_empty_clip
            .saturating_add(other.slots_prepared_skipped_empty_clip);
        self.slots_unprepared = self.slots_unprepared.saturating_add(other.slots_unprepared);
        self.slots_skipped_empty_clip = self
            .slots_skipped_empty_clip
            .saturating_add(other.slots_skipped_empty_clip);
        self.scissor_sets = self.scissor_sets.saturating_add(other.scissor_sets);
        self.line_draws = self.line_draws.saturating_add(other.line_draws);
        self.curve_draws = self.curve_draws.saturating_add(other.curve_draws);
        self.dash_draws = self.dash_draws.saturating_add(other.dash_draws);
        self.indirect_draws = self.indirect_draws.saturating_add(other.indirect_draws);
        self.draws_emitted = self.draws_emitted.saturating_add(other.draws_emitted);
    }

    pub(crate) fn record(&mut self, slot: SlotEncode) {
        if slot.prepared {
            self.slots_prepared = self.slots_prepared.saturating_add(1);
        }
        match slot.outcome {
            SlotEncodeOutcome::Encoded => {
                self.slots_drawn = self.slots_drawn.saturating_add(1);
            }
            SlotEncodeOutcome::SkippedEmptyClip => {
                self.slots_skipped_empty_clip = self.slots_skipped_empty_clip.saturating_add(1);
                if slot.prepared {
                    self.slots_prepared_skipped_empty_clip =
                        self.slots_prepared_skipped_empty_clip.saturating_add(1);
                }
            }
            SlotEncodeOutcome::Unprepared => {
                self.slots_unprepared = self.slots_unprepared.saturating_add(1);
            }
        }
        if slot.scissor_set {
            self.scissor_sets = self.scissor_sets.saturating_add(1);
        }
        self.line_draws = self.line_draws.saturating_add(slot.line_draws);
        self.curve_draws = self.curve_draws.saturating_add(slot.curve_draws);
        self.dash_draws = self.dash_draws.saturating_add(slot.dash_draws);
        self.indirect_draws = self
            .indirect_draws
            .saturating_add(slot.curve_draws.saturating_add(slot.dash_draws));
        self.draws_emitted = self.draws_emitted.saturating_add(slot.draws());
    }
}

/// One encoded slot, returned to the coverage frame loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SlotEncode {
    /// Whether the slot holds a prepared item.
    pub(crate) prepared: bool,
    /// What the encoder did with the slot.
    pub(crate) outcome: SlotEncodeOutcome,
    /// Whether one `set_scissor_rect` call was encoded.
    pub(crate) scissor_set: bool,
    /// Non-indexed solid line draws.
    pub(crate) line_draws: u64,
    /// Curve indirect draws.
    pub(crate) curve_draws: u64,
    /// Dash indirect draws.
    pub(crate) dash_draws: u64,
}

impl SlotEncode {
    pub(crate) const fn draws(&self) -> u64 {
        self.line_draws
            .saturating_add(self.curve_draws)
            .saturating_add(self.dash_draws)
    }
}

/// Per-slot result of one coverage encoding call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotEncodeOutcome {
    /// The slot encoded its prepared item.
    Encoded,
    /// The resolved clip is `Empty`; no scissor and no draw were encoded.
    SkippedEmptyClip,
    /// The slot has no prepared item; the scissor was set but nothing drew.
    Unprepared,
}

/// Prepare, compute and encode counters for one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineFrameStats {
    /// Prepare-time planned work. Clip-independent; legacy meaning preserved.
    pub prepared: LineDrawStats,
    /// Compute calls observed by the tracked compute encoder.
    pub compute: LineComputeStats,
    /// Actual encoded draws, scissor sets and slot outcomes.
    pub encoded: LineEncodeStats,
}

/// One prepared curve path in a frame plan.
#[derive(Debug)]
pub(crate) struct PlannedCurve {
    pub(crate) id: PathId,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) cap_count: u32,
    /// Draw calls the render stage issues for this path.
    pub(crate) planned_draws: u32,
    /// The flatten expansion was pending when this path was prepared.
    pub(crate) expansion_pending: bool,
}

#[derive(Debug)]
pub(crate) struct PlannedLine {
    pub(crate) id: LineId,
    pub(crate) runs: Vec<std::ops::Range<u32>>,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) arc_segments: u32,
    pub(crate) dash: bool,
    /// Draw calls the render stage issues for this line: the solid strip passes
    /// or the single dash indirect draw.
    pub(crate) planned_draws: u32,
    /// Run-id bytes this line recorded during prepare.
    ///
    /// Kept so the instanced skip can report what it removed without asking
    /// the upload collector.
    pub(crate) run_id_bytes: u64,
    /// Per-artist values for the instanced short-line fast path, when the
    /// prepared line qualifies.
    #[cfg(feature = "experimental-depth")]
    pub(crate) instanced: Option<InstancedLine>,
    /// Descriptor the fused batch loop already built for this line.
    ///
    /// A batched line never builds an [`InstancedLine`]: the loop encodes the
    /// descriptor directly, and the plan only stamps its painter rank. The two
    /// fields are exclusive, so a line appears in at most one descriptor slot.
    #[cfg(feature = "experimental-depth")]
    pub(crate) batch: Option<InstanceDescriptor>,
}

/// Prepared item addressed by one frame slot.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DrawTarget {
    /// Index into `LineFramePlan::items`.
    Line(usize),
    /// Index into `LineFramePlan::curves`.
    Curve(usize),
}

/// Prepared frame draw list. Resource uploads have already been queued before
/// the outer render pass begins. The plan belongs to one renderer instance and
/// carries that prepare generation id and target size; encoding it on another
/// renderer, after a newer prepare, a target change, a resource removal or a
/// clear returns `LineError::PlanInstanceMismatch`,
/// `LineError::StaleFramePlan` or `LineError::PlanTargetMismatch`.
///
/// Draw encoding walks [`Self::ordered_slots`]. Each slot applies one clip
/// action and then emits its prepared item; an Artist's segment, join, cap,
/// dash and curve sub-passes stay contiguous inside its slot.
#[derive(Debug)]
pub struct LineFramePlan {
    /// Validated frame metadata, shared with the renderer's cached layout.
    ///
    /// The plan is immutable once built, so sharing it costs one atomic bump
    /// and lets the cache keep a complete plan while a frame holds its own.
    frame: Arc<FramePlan>,
    items: Vec<PlannedLine>,
    curves: Vec<PlannedCurve>,
    prepared: Vec<Option<DrawTarget>>,
    stats: LineDrawStats,
    instance: LineRendererInstance,
    frame_id: u64,
    target: LineTargetInfo,
    alpha: FrameAlphaMode,
    #[cfg(feature = "experimental-depth")]
    instances: Vec<InstanceDescriptor>,
    #[cfg(feature = "experimental-depth")]
    instance_of: Vec<Option<u32>>,
    /// Per slot: whether the per-artist encoder consumes its uniform and run
    /// ids this frame.
    ///
    /// Filled by [`Self::build_instances`], which is the only place that knows
    /// the painter order and the instanced decision together. A slot the frame
    /// draws through an instanced batch is `false`; every other slot is `true`.
    #[cfg(feature = "experimental-depth")]
    uniform_spans: Vec<Option<UniformSpan>>,
    /// Uniform buffer every arena span in this plan belongs to.
    ///
    /// Held once per plan instead of once per span: every arena line reads
    /// the same buffer, so a span only needs its offset.
    #[cfg(feature = "experimental-depth")]
    uniform_target: Option<wgpu::Buffer>,
    instancing: LineInstancing,
    /// Observation-only prepare breakdown, zero unless a probe is attached.
    ///
    /// The probe never changes what prepare does; it only splits the one
    /// `prepare_frame_experimental` duration the caller already measures.
    #[cfg(feature = "experimental-depth")]
    prepare_probe: PrepareProbe,
}

impl LineFramePlan {
    pub(crate) fn new(
        instance: LineRendererInstance,
        frame_id: u64,
        target: LineTargetInfo,
        alpha: FrameAlphaMode,
        frame: Arc<FramePlan>,
        instancing: LineInstancing,
    ) -> Self {
        let prepared = vec![None; frame.len()];
        #[cfg(feature = "experimental-depth")]
        let instance_of = vec![None; frame.len()];
        #[cfg(feature = "experimental-depth")]
        let uniform_spans = Vec::new();
        Self {
            frame,
            items: Vec::new(),
            curves: Vec::new(),
            prepared,
            stats: LineDrawStats::default(),
            instance,
            frame_id,
            target,
            alpha,
            #[cfg(feature = "experimental-depth")]
            instances: Vec::new(),
            #[cfg(feature = "experimental-depth")]
            instance_of,
            #[cfg(feature = "experimental-depth")]
            uniform_spans,
            #[cfg(feature = "experimental-depth")]
            uniform_target: None,
            instancing,
            #[cfg(feature = "experimental-depth")]
            prepare_probe: PrepareProbe::default(),
        }
    }

    pub(crate) fn frame_id(&self) -> u64 {
        self.frame_id
    }

    pub(crate) fn alpha_mode(&self) -> FrameAlphaMode {
        self.alpha
    }

    /// Renderer instance this plan was prepared by.
    pub fn renderer_instance(&self) -> LineRendererInstance {
        self.instance
    }

    /// Physical target size this plan was prepared for.
    pub fn target(&self) -> LineTargetInfo {
        self.target
    }

    /// Slot id at one position in [`Self::ordered_slots`].
    pub fn slot_at(&self, draw_index: usize) -> Option<u32> {
        self.frame.slot_at(draw_index)
    }

    /// Clip outcome resolved for one position in [`Self::ordered_slots`].
    ///
    /// This is the same outcome the opaque encoder applies. The coverage path
    /// passes it to `CoveragePassDesc::for_clip` so both routes use one clip.
    pub fn clip_outcome(&self, draw_index: usize) -> Option<ClipOutcome> {
        self.frame.clip_outcome(draw_index)
    }

    /// Target size the clip plan was resolved for.
    pub fn clip_target(&self) -> ClipTarget {
        self.frame.clip_target()
    }

    /// Slot ids in draw order; the first entry draws first.
    pub fn ordered_slots(&self) -> &[u32] {
        self.frame.ordered_slots()
    }

    /// Stats for this frame's prepare step.
    pub fn stats(&self) -> LineDrawStats {
        self.stats
    }

    /// Record the real upload-write and copy counts observed after the request
    /// loop.
    ///
    /// Prepare builds the rest of the stats as it walks the requests; the
    /// upload collector's counts are only final once every request has run, so
    /// they are stamped here.
    /// Count of slots this frame draws through an instanced batch.
    ///
    /// Only an On plan that built descriptors can report a non-zero value.
    #[cfg(feature = "experimental-depth")]
    pub fn instanced_slot_count(&self) -> u32 {
        u32::try_from(self.instances.len()).unwrap_or(u32::MAX)
    }

    /// Count of prepared slots this frame still draws per artist.
    ///
    /// This is the set whose per-artist uniform and run ids a batch does not
    /// replace, so it is what an upload skip must leave alone.
    #[cfg(feature = "experimental-depth")]
    pub fn legacy_slot_count(&self) -> u32 {
        u32::try_from(self.items.len().saturating_sub(self.instances.len())).unwrap_or(u32::MAX)
    }

    pub(crate) fn set_upload_counts(&mut self, calls: u64, copies: u64) {
        self.stats.upload_calls = calls;
        self.stats.copy_commands = copies;
    }

    /// The observation-only prepare split for this frame.
    #[cfg(feature = "experimental-depth")]
    pub fn prepare_probe(&self) -> PrepareProbe {
        self.prepare_probe
    }

    /// Replace the prepare split once every stage has run.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn set_prepare_probe(&mut self, probe: PrepareProbe) {
        self.prepare_probe = probe;
    }

    /// Record what the merged point upload did this frame.
    pub(crate) fn set_merged_point_counts(&mut self, spans: u64, gap_bytes: u64) {
        self.stats.merged_point_spans = spans;
        self.stats.merged_point_gap_bytes = gap_bytes;
    }

    /// Bytes the frame asked to change, before any merge.
    ///
    /// This is the sum of the payloads the requests produced. A merge only
    /// changes how many copies carry these bytes, never their total. The
    /// bytes an instanced batch made unnecessary are reported separately as
    /// [`LineDrawStats::skipped_bytes`], so the two accounts stay independent.
    pub fn requested_bytes(&self) -> u64 {
        self.stats
            .point_upload_bytes
            .saturating_add(self.stats.run_id_upload_bytes)
            .saturating_add(self.stats.uniform_upload_bytes)
            .saturating_add(self.stats.dash_upload_bytes)
            .saturating_add(self.stats.curve_command_upload_bytes)
            .saturating_add(self.stats.curve_bound_upload_bytes)
            .saturating_add(self.stats.curve_cap_upload_bytes)
    }

    /// Record the byte account: what the frame needed and what the flush
    /// would copy.
    ///
    /// `uploaded` is the sum of every recorded span, so it includes the owned
    /// bytes a merge pulled in between two dirty windows. The skipped bytes
    /// are recorded by [`Self::prepare_instances`], which is the only place
    /// that knows which writes a batch replaces.
    pub(crate) fn set_byte_account(&mut self, requested: u64, uploaded: u64) {
        self.stats.requested_bytes = requested;
        self.stats.uploaded_bytes = uploaded;
    }

    /// Whether this frame has any line draw.
    ///
    /// This keeps the single-kind meaning used before curves joined a frame:
    /// it reports lines only. For a unified frame use [`Self::draw_count`].
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Number of frame slots, one per requested line or path.
    pub fn slot_count(&self) -> usize {
        self.frame.len()
    }

    /// Number of slots that will encode at least one draw.
    ///
    /// Hidden, zero-width, zero-length and `Empty`-clipped slots are excluded;
    /// a frame returns zero here while the outer pass still clears once.
    pub fn draw_count(&self) -> usize {
        self.frame
            .ordered_slots()
            .iter()
            .enumerate()
            .filter(|(draw_index, slot)| {
                self.prepared(**slot).is_some()
                    && matches!(
                        self.clip_action(*draw_index, **slot),
                        Ok(ScissorAction::Set(_))
                    )
            })
            .count()
    }

    /// Geometry kind of one prepared slot, or `None` when nothing was prepared.
    ///
    /// A hidden, zero-width or zero-length request keeps its slot but prepares no
    /// item; that slot reports `None` here and must not be scheduled as drawable.
    pub fn slot_kind(&self, slot: u32) -> Option<LineSlotKind> {
        match self.prepared(slot)? {
            DrawTarget::Line(index) => self.items.get(index).map(|item| {
                if item.dash {
                    LineSlotKind::Dash
                } else {
                    LineSlotKind::Line
                }
            }),
            DrawTarget::Curve(index) => self.curves.get(index).map(|_| LineSlotKind::Curve),
        }
    }

    /// Draw calls the prepared item in one slot expects to issue.
    ///
    /// This is the same figure the opaque encoder emits: solid strip/join/cap
    /// draws, one dash indirect draw, or the curve indirect draws. `None` means
    /// the slot prepared nothing.
    pub fn slot_planned_draws(&self, slot: u32) -> Option<u32> {
        match self.prepared(slot)? {
            DrawTarget::Line(index) => self.items.get(index).map(|item| item.planned_draws),
            DrawTarget::Curve(index) => self.curves.get(index).map(|item| item.planned_draws),
        }
    }

    /// Whether any prepared slot is a dash line.
    ///
    /// The integration route uses this to install the dash coverage stage before
    /// encoding the first frame that contains a dash artist.
    pub fn has_dash(&self) -> bool {
        self.items.iter().any(|item| item.dash)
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

    /// Instancing switch this plan was prepared with.
    pub fn instancing(&self) -> LineInstancing {
        self.instancing
    }

    /// Whether this plan carries at least one instanced descriptor.
    #[cfg(feature = "experimental-depth")]
    pub fn has_instances(&self) -> bool {
        !self.instances.is_empty()
    }

    /// Descriptors built for this plan, dense in painter order.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn instances(&self) -> &[InstanceDescriptor] {
        &self.instances
    }

    /// Uniform range of one draw position, when the slot is an arena line.
    ///
    /// `draw_index` is a position in [`Self::ordered_slots`], matching what the
    /// encoders walk. A slot that is not a prepared arena line has no range.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn uniform_span(&self, draw_index: usize) -> Option<UniformRange<'_>> {
        let slot = self.frame.slot_at(draw_index)?;
        let Some(DrawTarget::Line(index)) = self.prepared(slot) else {
            return None;
        };
        let span = self.uniform_spans.get(index)?.as_ref()?;
        Some(UniformRange {
            target: self.uniform_target.as_ref()?,
            span,
        })
    }

    /// Record the uniform buffer every arena span of this plan belongs to.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn set_uniform_target(&mut self, target: wgpu::Buffer) {
        self.uniform_target = Some(target);
    }

    /// Dense instance index of one slot, or `None` when it draws per artist.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn instance_of(&self, slot: u32) -> Option<u32> {
        self.instance_of.get(slot as usize).copied().flatten()
    }

    /// Whether the frame draws at least one slot through an instanced batch.
    ///
    /// This is the frame-level question the prepare loop asks before it
    /// decides to skip per-artist uploads: without a descriptor no slot can be
    /// drawn instanced, so every slot still needs its legacy data.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn draws_any_instanced(&self) -> bool {
        self.instancing == LineInstancing::On && !self.instances.is_empty()
    }

    /// Build the descriptor list and the slot-to-instance map for this plan.
    ///
    /// Runs as a second pass over the painter order because `push` sees the
    /// request order, and `painter_rank` must be the draw index. Only slots
    /// whose prepared line qualified contribute a descriptor, so a contiguous
    /// run of instanced slots maps to a contiguous instance range.
    ///
    /// The descriptor vectors are reused across frames: the capacities stay
    /// allocated, so a steady-state frame performs no allocation here.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn build_instances(&mut self) {
        self.instances.clear();
        self.instance_of.clear();
        if self.instancing != LineInstancing::On {
            return;
        }
        self.instance_of.resize(self.frame.len(), None);
        let viewport = [self.target.width as f32, self.target.height as f32];
        for (draw_index, slot) in self.frame.ordered_slots().iter().copied().enumerate() {
            let Some(DrawTarget::Line(index)) = self.prepared(slot) else {
                continue;
            };
            let Some(item) = self.items.get(index) else {
                continue;
            };
            let Ok(painter_rank) = u32::try_from(draw_index) else {
                continue;
            };
            // A batched line arrives with its descriptor already encoded; the
            // per-line path arrives with the per-artist values and needs the
            // frame-wide fields stamped on. Both produce the same 64 bytes.
            let descriptor = match (item.batch, item.instanced) {
                (Some(mut descriptor), _) => {
                    descriptor.painter_rank = painter_rank;
                    descriptor
                }
                (None, Some(instanced)) => InstanceDescriptor {
                    anchor_offset: [
                        instanced.anchor_offset[0] as f32,
                        instanced.anchor_offset[1] as f32,
                    ],
                    scale: [instanced.scale[0] as f32, instanced.scale[1] as f32],
                    viewport,
                    half_width: instanced.half_width,
                    point_base: instanced.point_base,
                    color: instanced.color_linear,
                    painter_rank,
                    pad0: 0,
                    pad1: 0,
                    pad2: 0,
                },
                (None, None) => continue,
            };
            self.instance_of[slot as usize] = Some(self.instances.len() as u32);
            self.instances.push(descriptor);
        }
    }

    pub(crate) fn curve_items(&self) -> &[PlannedCurve] {
        &self.curves
    }

    pub(crate) fn prepared(&self, slot: u32) -> Option<DrawTarget> {
        self.prepared.get(slot as usize).copied().flatten()
    }

    /// Clip action for the slot the encoder is about to draw.
    ///
    /// The slot id is checked against the plan's ordered list, so a clip
    /// resolved for a different order fails instead of applying another
    /// Artist's scissor.
    pub(crate) fn clip_action(
        &self,
        draw_index: usize,
        slot: u32,
    ) -> Result<ScissorAction, LineError> {
        let clips = self.frame.clips();
        clips
            .action_for_slot(draw_index, slot, clips.target())
            .map_err(FrameError::Clip)
            .map_err(LineError::Frame)
    }

    pub(crate) fn line_slot(&self, index: usize) -> Result<u32, LineError> {
        self.frame
            .line_slot(index)
            .ok_or(LineError::InvalidConfiguration {
                name: "line slot mapping",
            })
    }

    pub(crate) fn path_slot(&self, index: usize) -> Result<u32, LineError> {
        self.frame
            .path_slot(index)
            .ok_or(LineError::InvalidConfiguration {
                name: "path slot mapping",
            })
    }

    /// Push one prepared curve for `slot`.
    ///
    /// `slot` comes from [`FramePlan::path_slot`] for the same request index.
    pub(crate) fn push_curve(&mut self, slot: u32, update: CurveUpdate) {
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
        self.prepared[slot as usize] = Some(DrawTarget::Curve(self.curves.len()));
        self.curves.push(PlannedCurve {
            id: update.id,
            cap: update.appearance.cap,
            join: update.appearance.join,
            cap_count: update.cap_count,
            planned_draws: 2 + u32::from(
                update.appearance.cap == LineCap::Round && update.cap_count > 0,
            ),
            expansion_pending: update.expansion_encoded,
        });
    }

    /// Push one prepared line's geometry for `slot`.
    ///
    /// `slot` comes from [`FramePlan::line_slot`] for the same request index.
    /// The per-artist uniform and run-id byte counts arrive later, from
    /// [`Self::set_legacy_counts`], because the frame records those writes only
    /// after the instanced decision is known.
    pub(crate) fn push_geometry(&mut self, slot: u32, id: LineId, update: LineUpdate) {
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
        #[cfg(feature = "experimental-depth")]
        self.uniform_spans.push(update.uniform_span);
        self.prepared[slot as usize] = Some(DrawTarget::Line(self.items.len()));
        let planned_draws = if dash.is_some() {
            1
        } else {
            update.plan.draw_calls
        };
        self.items.push(PlannedLine {
            id,
            runs: update.runs,
            run_id_bytes: 0,
            cap: update.appearance.cap,
            join: update.appearance.join,
            arc_segments: update.arc_segments,
            dash: dash.is_some(),
            planned_draws,
            #[cfg(feature = "experimental-depth")]
            instanced: update.instanced,
            #[cfg(feature = "experimental-depth")]
            batch: None,
        });
    }

    /// Record a batch-only item. Its descriptor owns addressing; no run Vec is needed.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn push_batched(
        &mut self,
        slot: u32,
        id: LineId,
        appearance: LineAppearance,
        prepared: super::renderer::batch::BatchPrepared,
    ) {
        self.stats.line_count += 1;
        self.stats.point_count += 2;
        self.stats.segment_vertex_count += 12;
        self.stats.draw_calls += 1;
        self.stats.point_upload_bytes += prepared.point_bytes;
        self.stats.data_point_scans += prepared.scanned_points;
        self.uniform_spans.push(None);
        self.prepared[slot as usize] = Some(DrawTarget::Line(self.items.len()));
        self.items.push(PlannedLine {
            id,
            runs: Vec::new(),
            run_id_bytes: 0,
            cap: appearance.cap,
            join: appearance.join,
            arc_segments: 0,
            dash: false,
            planned_draws: 1,
            instanced: None,
            batch: Some(prepared.descriptor),
        });
    }

    /// Record the per-artist byte counts a slot's legacy write produced.
    ///
    /// The plan already holds the slot's geometry; the legacy pass only adds
    /// the two byte counts the skip accounting needs, so a slot the batch draws
    /// keeps a zero run-id count and reports no uniform bytes.
    pub(crate) fn set_legacy_counts(
        &mut self,
        slot: u32,
        run_id_bytes: u64,
        uniform_bytes: u64,
    ) -> Result<(), LineError> {
        let Some(DrawTarget::Line(index)) = self.prepared(slot) else {
            return Ok(());
        };
        let Some(item) = self.items.get_mut(index) else {
            return Ok(());
        };
        item.run_id_bytes = run_id_bytes;
        self.stats.run_id_upload_bytes += run_id_bytes;
        self.stats.uniform_upload_bytes += uniform_bytes;
        Ok(())
    }

    /// Account for the per-artist writes an instanced batch replaced.
    ///
    /// Called instead of the legacy pass for every slot the batch draws, so the
    /// skipped byte total still reports what the skip saved even though the
    /// writes were never recorded.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn note_skipped_instanced(&mut self) {
        self.stats.skipped_bytes = 0;
        if !self.draws_any_instanced() {
            return;
        }
        let mut skipped_bytes = 0_u64;
        for (index, item) in self.items.iter().enumerate() {
            if item.instanced.is_none() && item.batch.is_none() {
                continue;
            }
            if let Some(span) = self.uniform_spans.get(index).and_then(Option::as_ref)
                && span.written
            {
                skipped_bytes = skipped_bytes.saturating_add(span.len);
            }
            skipped_bytes = skipped_bytes.saturating_add(item.run_id_bytes);
        }
        self.stats.skipped_bytes = skipped_bytes;
    }
}

/// Check that a plan belongs to this renderer instance.
///
/// This is the owner-only check used by submission confirmation: an owned old
/// generation must remain usable, so this deliberately ignores the frame id and
/// target that [`check_plan_binding`] also validates.
pub(crate) fn check_plan_owner(
    prepared_instance: LineRendererInstance,
    current_instance: LineRendererInstance,
) -> Result<(), LineError> {
    if prepared_instance == current_instance {
        Ok(())
    } else {
        Err(LineError::PlanInstanceMismatch {
            prepared: prepared_instance,
            current: current_instance,
        })
    }
}

/// Check that a plan still belongs to this renderer instance, generation and
/// target.
///
/// The instance check runs first: a plan from another renderer is always
/// reported as foreign, even when its generation id and size happen to match.
pub(crate) fn check_plan_binding(
    prepared_instance: LineRendererInstance,
    current_instance: LineRendererInstance,
    prepared_frame: u64,
    current_frame: u64,
    prepared_target: LineTargetInfo,
    current_target: LineTargetInfo,
) -> Result<(), LineError> {
    check_plan_owner(prepared_instance, current_instance)?;
    check_frame_id(prepared_frame, current_frame)?;
    if prepared_target != current_target {
        return Err(LineError::PlanTargetMismatch {
            prepared: prepared_target,
            current: current_target,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests;
