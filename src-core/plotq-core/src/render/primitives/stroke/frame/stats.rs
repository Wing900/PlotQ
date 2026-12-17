//! Prepare, compute and encode observations for one stroke frame.

#[cfg(feature = "experimental-depth")]
use std::time::Duration;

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

/// Work reported by one prepared line frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LineDrawStats {
    /// Number of lines that produced at least one draw.
    pub line_count: u32,
    /// Compact point count across drawn lines.
    pub point_count: u32,
    /// Segment vertices or index entries submitted.
    pub segment_vertex_count: u64,
    /// Join vertices or index entries submitted. Zero for Round joins.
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
    /// GPU stroke triangle selection passes encoded before the solid draw.
    #[cfg(feature = "experimental-join-filter")]
    pub join_filter_calls: u32,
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
    /// Indexed and non-indexed draws for solid lines and discs.
    pub line_draws: u64,
    /// `draw_indirect` calls for curve paths.
    pub curve_draws: u64,
    /// `draw_indirect` calls for dash lines.
    pub dash_draws: u64,
    /// Curve and dash indirect calls plus selected segment and join draws.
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
    /// Indexed and non-indexed solid line draws.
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
