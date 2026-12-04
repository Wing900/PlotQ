//! Construction, inspection and ordered-slot routing for a frame plan.

use super::*;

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
        let opaque_slots = vec![false; frame.len()];
        #[cfg(feature = "experimental-depth")]
        let instance_of = vec![None; frame.len()];
        #[cfg(feature = "experimental-depth")]
        let uniform_spans = Vec::new();
        Self {
            frame,
            items: Vec::new(),
            curves: Vec::new(),
            prepared,
            opaque_slots,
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

    pub(crate) fn set_slot_alpha(&mut self, slot: u32, alpha: f32) {
        self.opaque_slots[slot as usize] = alpha == 1.0;
    }

    pub(crate) fn opaque_at(&self, draw_index: usize) -> bool {
        self.slot_at(draw_index)
            .is_some_and(|slot| self.opaque_slots[slot as usize])
            && self.instancing == LineInstancing::Off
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

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn remap_instance_ranks(&mut self, ranks: &[u32]) {
        for descriptor in &mut self.instances {
            descriptor.painter_rank = ranks[descriptor.painter_rank as usize];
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
}
