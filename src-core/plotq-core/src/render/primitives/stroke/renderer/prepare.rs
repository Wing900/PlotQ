//! Request validation, preparation and resident resource updates.
use std::ops::Range;
use std::sync::Arc;

use super::super::curve::{CurveResources, CurveUpdateInput};
use super::super::frame::FrameAlphaMode;
use super::super::resources::{LineResources, LineUpdateInput, POINT_ALIGN, PendingLineUpdate};
use super::super::{
    CurveRenderRequest, LineError, LineFramePlan, LineRenderRequest, LineTargetInfo, curve, dash,
};
use super::LineRenderer;
use super::layout::BatchLayout;
use super::store::LineSlotRef;
use crate::draw::frame::{FrameSlot, FrameTarget};
use crate::render::core::memory::upload::{FrameToken, UploadSource};

/// Target and alpha policy for one prepare call.
#[derive(Clone, Copy)]
struct PrepareTarget<'a> {
    target: LineTargetInfo,
    mode: FrameAlphaMode,
    ordered_depth: bool,
    ranks: Option<&'a [u32]>,
}

impl LineRenderer {
    fn ensure_curve_pipelines(&mut self, device: &wgpu::Device) -> Result<(), LineError> {
        if self.curve_pipelines.is_none() {
            self.curve_pipelines = Some(curve::create_pipelines(device)?);
        }
        Ok(())
    }

    fn ensure_dash_pipelines(&mut self, device: &wgpu::Device) -> Result<(), LineError> {
        if self.dash_pipelines.is_none() {
            self.dash_pipelines = Some(dash::pipeline::create_pipelines(
                device,
                self.format,
                self.sample_count,
            )?);
        }
        Ok(())
    }

    /// Prepare all line requests and queue their point/uniform writes.
    ///
    /// This must run before the outer render pass begins. It does not clear,
    /// begin a pass, submit or present. Data revisions upload points; view,
    /// style and target-size changes upload only the uniform. Duplicate
    /// `LineId` values in one frame are rejected because the uniform is
    /// per-line, not per-draw. Each successful call advances the plan
    /// generation; older plans become stale.
    pub fn prepare_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
    ) -> Result<LineFramePlan, LineError> {
        self.prepare_frame_with_paths(device, queue, target, requests, &[])
    }

    /// Prepare line and curve requests into one frame plan.
    ///
    /// Both kinds share one generation id and one render pass. Curve control
    /// points and generated polylines stay resident; the flatten compute passes
    /// are encoded by [`Self::encode_compute`] only when the expansion is stale.
    /// A dash pattern on a curve is rejected here instead of falling back to a
    /// solid stroke.
    ///
    /// This entry keeps the historical order (lines, then curves) and requests
    /// no clip. Use [`Self::prepare_frame_unified`] for explicit slot metadata.
    pub fn prepare_frame_with_paths(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
    ) -> Result<LineFramePlan, LineError> {
        let slots = legacy_slots(requests.len(), paths.len())?;
        self.prepare_frame_unified(device, queue, target, requests, paths, &slots)
    }

    /// Prepare lines and paths with explicit per-slot order and clip metadata.
    ///
    /// `slots` must contain one [`FrameSlot`] per request, with unique dense
    /// slot ids, explicit request targets and finite zorders. Frame metadata,
    /// request ids and static request styles are validated before any resident
    /// buffer, upload or the frame generation changes. Compute encoding stays in
    /// [`Self::encode_compute`] and still runs before the render pass.
    ///
    /// # Failure semantics
    ///
    /// Target, request-set, frame-metadata and static style checks run before
    /// the generation/target commit. A failure there leaves the renderer and its
    /// resident resources unchanged. After the commit, the per-request resource
    /// updates run in order; a later device, allocation or parameter failure
    /// keeps the updates already made, keeps the advanced generation, and does
    /// not make older plans valid again. No automatic rollback is claimed.
    pub fn prepare_frame_unified(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<LineFramePlan, LineError> {
        self.prepare_frame_with_mode(
            device,
            queue,
            PrepareTarget {
                target,
                mode: FrameAlphaMode::Opaque,
                ordered_depth: false,
                ranks: None,
            },
            requests,
            paths,
            slots,
        )
    }

    /// Prepare a frame for an experimental alpha route.
    ///
    /// This general alpha entry accepts finite style
    /// alpha in `0..=1`; the default entry keeps rejecting any alpha other than
    /// `1.0`. The choice is per call and leaves no global state, so a later
    /// normal frame is unaffected. A plan from this entry is rejected by
    /// [`Self::encode`] and must be encoded per slot through the coverage or
    /// depth interface.
    ///
    /// Static metadata validation and failure semantics match
    /// [`Self::prepare_frame_unified`].
    #[cfg(feature = "experimental-depth")]
    pub fn prepare_frame_experimental(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<LineFramePlan, LineError> {
        self.prepare_frame_with_mode(
            device,
            queue,
            PrepareTarget {
                target,
                mode: FrameAlphaMode::Experimental,
                ordered_depth: false,
                ranks: None,
            },
            requests,
            paths,
            slots,
        )
    }

    /// Prepare a frame for the depth route.
    ///
    /// This entry enables descriptor-only preparation for supported instances.
    /// Consume its plan through the ordered-depth route; coverage and generic
    /// per-slot encoders require `prepare_frame_experimental` instead.
    #[cfg(feature = "experimental-depth")]
    pub fn prepare_frame_depth(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<LineFramePlan, LineError> {
        self.prepare_frame_with_mode(
            device,
            queue,
            PrepareTarget {
                target,
                mode: FrameAlphaMode::Experimental,
                ordered_depth: true,
                ranks: None,
            },
            requests,
            paths,
            slots,
        )
    }

    /// Prepare strokes at ranks assigned by a mixed-primitive coordinator.
    #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
    pub(crate) fn prepare_frame_depth_ranked(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        ordered: (&[FrameSlot], &[u32]),
    ) -> Result<LineFramePlan, LineError> {
        let (slots, ranks) = ordered;
        self.prepare_frame_with_mode(
            device,
            queue,
            PrepareTarget {
                target,
                mode: FrameAlphaMode::Experimental,
                ordered_depth: true,
                ranks: Some(ranks),
            },
            requests,
            paths,
            slots,
        )
    }

    fn prepare_frame_with_mode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        prepare: PrepareTarget<'_>,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<LineFramePlan, LineError> {
        let PrepareTarget {
            target,
            mode,
            ordered_depth,
            ranks,
        } = prepare;
        #[cfg(feature = "experimental-depth")]
        let instancing = if ordered_depth {
            self.instancing
        } else {
            super::super::LineInstancing::Off
        };
        #[cfg(not(feature = "experimental-depth"))]
        let instancing = self.instancing;
        #[cfg(not(feature = "experimental-depth"))]
        let _ = ordered_depth;
        #[cfg(feature = "experimental-depth")]
        let mut probe = super::super::frame::PrepareProbe::default();
        #[cfg(feature = "experimental-depth")]
        let mut probe_at = std::time::Instant::now();
        self.check_target(target)?;
        if let Some(ranks) = ranks
            && (ranks.len() != slots.len() || ranks.iter().any(|rank| *rank >= 65536))
        {
            return Err(LineError::InvalidConfiguration {
                name: "scene painter ranks",
            });
        }
        validate_request_set(requests, paths, &mut self.id_scratch)?;
        preflight_requests(requests, paths, mode)?;
        // The plan, painter order and slot maps are pure functions of the
        // target, the alpha mode and the slot list. A dense frame replaces
        // endpoints and keeps all three, so they are rebuilt only when the
        // structural key changes. The per-line data checks still run below.
        let rebuild = !self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.matches(target, mode, requests.len(), paths.len(), slots));
        if rebuild {
            match self.layout.as_mut() {
                Some(layout) => {
                    layout.rebuild(target, mode, requests.len(), paths.len(), slots)?;
                }
                None => {
                    self.layout = Some(BatchLayout::build(
                        target,
                        mode,
                        requests.len(),
                        paths.len(),
                        slots,
                    )?);
                }
            }
        }
        let frame_id = self.next_frame_id(target)?;
        self.target = Some(target);
        self.frame_id = frame_id;
        self.submission.clear_computed();
        self.uploads
            .borrow_mut()
            .begin_frame(FrameToken::new(frame_id), device);
        if let Some(arena) = self.arena.as_mut() {
            arena.recycle_confirmed();
            arena.begin_frame();
        }
        #[cfg(feature = "experimental-depth")]
        {
            probe.validate = probe_at.elapsed();
            probe_at = std::time::Instant::now();
        }
        // Stable requests reuse exact identities; store generation/epoch checks
        // catch removal, slot reuse and clear without a hot-path hash lookup.
        let mut resolved = std::mem::take(&mut self.frame_scratch.resolved);
        self.identities.resolve_into(
            requests,
            &mut self.lines,
            &self.pipelines.bind_group_layout,
            self.arena.is_some(),
            &mut resolved,
        );
        if self.arena.is_some() {
            // Reserve the ranges this frame will bump-allocate before any
            // upload is recorded. A request that already holds a range large
            // enough for its input point count reuses it, so only the rest are
            // counted. Prepared point counts never exceed the input counts, so
            // a successful reserve rules out a growth in the middle of the
            // request loop.
            let mut points = 0_u64;
            let mut slots = 0_u64;
            for (index, request) in requests.iter().enumerate() {
                let style = request.line.style();
                if !style.visible || style.width_points == 0.0 || request.dash.is_some() {
                    continue;
                }
                let need = (request.line.data().len() as u64).next_multiple_of(POINT_ALIGN);
                let reuses = resolved[index]
                    .and_then(|reference| self.lines.get(reference))
                    .and_then(LineResources::arena_lease_capacity)
                    .is_some_and(|capacity| capacity >= need);
                if !reuses {
                    points = points.saturating_add(need);
                    slots += 1;
                }
            }
            if let Some(arena) = self.arena.as_mut() {
                arena.reserve(device, points, slots)?;
            }
        }
        #[cfg(feature = "experimental-depth")]
        {
            probe.reserve = probe_at.elapsed();
            probe_at = std::time::Instant::now();
        }
        let mut plan = LineFramePlan::new(
            self.instance,
            frame_id,
            target,
            mode,
            Arc::clone(self.layout.as_ref().map(BatchLayout::frame).ok_or(
                LineError::InvalidConfiguration {
                    name: "line batch layout",
                },
            )?),
            instancing,
        );
        for (index, request) in requests.iter().enumerate() {
            plan.set_slot_alpha(plan.line_slot(index)?, request.line.style().color[3]);
        }
        for (index, request) in paths.iter().enumerate() {
            plan.set_slot_alpha(plan.path_slot(index)?, request.path.style().color[3]);
        }
        // Every arena line reads the same uniform buffer, so the plan holds
        // the handle once and each span carries only its offset.
        #[cfg(feature = "experimental-depth")]
        if let Some(arena) = self.arena.as_ref() {
            plan.set_uniform_target(arena.uniforms().clone());
        }
        // The instanced decision runs after the request loop, so the plan can
        // name the exact upload spans a batch makes unnecessary. The loop below
        // records only geometry and point payloads; the per-artist uniform and
        // run-id writes are recorded afterwards, for the slots the batch does
        // not draw. Recording a write only to drop it costs the same as
        // recording one the frame keeps, so the skip has to happen here.
        // Both vectors are reused across frames: a dense frame prepares every
        // line every frame, so their length is the same each time.
        let mut pending = std::mem::take(&mut self.frame_scratch.pending);
        pending.clear();
        pending.resize_with(requests.len(), || None);
        // One run-range buffer for the whole loop. A dense frame copies every
        // line's prepared runs, and the plan keeps the copy, so the buffer is
        // handed on instead of being refilled in place.
        let mut runs = Vec::new();

        // The fused batch loop owns the short-line support range when the frame
        // can draw it as one instanced batch. It writes points and descriptors directly, so the per-line path only runs for requests it
        // declines.
        #[cfg(feature = "experimental-depth")]
        let mut batch_scratch = std::mem::take(&mut self.frame_scratch.batch);
        #[cfg(feature = "experimental-depth")]
        batch_scratch.begin_frame();
        #[cfg(feature = "experimental-depth")]
        let batched = ordered_depth
            && self.skip_legacy_uniforms
            && self.fuse_batch
            && instancing == super::super::LineInstancing::On
            && self.arena.is_some()
            && mode == FrameAlphaMode::Experimental;

        for (index, request) in requests.iter().enumerate() {
            let slot = plan.line_slot(index)?;
            #[cfg(feature = "experimental-depth")]
            let line_probe_at = std::time::Instant::now();
            #[cfg(feature = "experimental-depth")]
            if batched {
                let Self {
                    lines,
                    arena,
                    uploads,
                    frame_id,
                    ..
                } = self;
                let Some(reference) = resolved[index] else {
                    continue;
                };
                let Some(resources) = lines.get_mut(reference) else {
                    return Err(LineError::InvalidConfiguration {
                        name: "line resource",
                    });
                };
                let arena = arena
                    .as_mut()
                    .ok_or(LineError::InvalidConfiguration { name: "line arena" })?;
                let mut uploads = uploads.borrow_mut();
                let mut input = super::batch::BatchInput {
                    target,
                    frame_id: *frame_id,
                    arena,
                    uploads: &mut uploads,
                    queue,
                };
                let batched_line =
                    super::batch::prepare_one(resources, request, &mut input, &mut batch_scratch)?;
                if let Some(prepared) = batched_line {
                    super::batch::push(&mut plan, slot, request, prepared);
                    // Only descriptors and points are consumed for this slot.
                    pending[index] = None;
                    #[cfg(feature = "experimental-depth")]
                    {
                        // The fused loop encodes and packs in one pass, so the
                        // whole per-line cost is the scan it replaced.
                        let elapsed = line_probe_at.elapsed();
                        probe.geometry_scan += elapsed;
                    }
                    continue;
                }
            }
            let (update, reference) = self.prepare_line_geometry(
                device,
                queue,
                target,
                mode,
                request,
                resolved[index],
                &mut runs,
            )?;
            #[cfg(feature = "experimental-depth")]
            {
                let elapsed = line_probe_at.elapsed();
                let scan = update.as_ref().map_or(std::time::Duration::ZERO, |update| {
                    update.update.prepare_scan
                });
                probe.geometry_scan += scan;
                probe.geometry_bookkeeping += elapsed.saturating_sub(scan);
            }
            if let Some(update) = update {
                plan.push_geometry(slot, request.line.id(), update.update);
                pending[index] = Some((slot, update.legacy));
            }
            resolved[index] = reference;
        }
        #[cfg(feature = "experimental-depth")]
        {
            probe.geometry = probe_at.elapsed();

            probe_at = std::time::Instant::now();
        }
        // The instanced decision is part of the frame, not part of the upload
        // skip. Building descriptors here keeps the control arm a real control:
        // with instancing On it draws one batch whether or not the skip is
        // enabled, so a skip can only be credited with the uploads it removes.
        //
        // The skip is gated on the experimental mode as well as the switch. A
        // plan from `prepare_frame_unified` is encoded slot by slot by
        // `LineRenderer::encode`, which never issues an instanced batch, so
        // dropping its per-artist writes would leave a slot the encoder still
        // draws without the uniform and run ids it reads. Only the depth route
        // consumes descriptors, and it only accepts an experimental plan.
        #[cfg(feature = "experimental-depth")]
        let skip_legacy = self.skip_legacy_uniforms && ordered_depth;
        #[cfg(feature = "experimental-depth")]
        if instancing == super::super::LineInstancing::On && self.arena.is_some() {
            plan.build_instances();
            if let Some(ranks) = ranks {
                plan.remap_instance_ranks(ranks);
            }
            if skip_legacy {
                // The skipped writes never reach the GPU, so the lines that
                // would have recorded them must stop claiming that residency.
                // Without this, a later frame that draws the same slot per
                // artist would see an unchanged key and skip the re-upload the
                // legacy encoder needs.
                for (index, reference) in resolved.iter().enumerate() {
                    if plan.instance_of(plan.line_slot(index)?).is_some()
                        && let Some(resources) =
                            reference.and_then(|reference| self.lines.get_mut(reference))
                    {
                        resources.invalidate_legacy_residency();
                    }
                }
            }
        }
        #[cfg(feature = "experimental-depth")]
        {
            probe.instances = probe_at.elapsed();
            probe_at = std::time::Instant::now();
        }
        for (index, _request) in requests.iter().enumerate() {
            let Some((slot, legacy)) = pending[index].take() else {
                continue;
            };
            let Some(legacy) = legacy else {
                continue;
            };
            #[cfg(feature = "experimental-depth")]
            if skip_legacy && plan.instance_of(slot).is_some() {
                continue;
            }
            let reference = resolved[index].ok_or(LineError::InvalidConfiguration {
                name: "line resource",
            })?;
            let Self {
                lines,
                arena,
                uploads,
                ..
            } = self;
            let resources = lines
                .get_mut(reference)
                .ok_or(LineError::InvalidConfiguration {
                    name: "line resource",
                })?;
            let mut uploads = uploads.borrow_mut();
            let (run_id_bytes, uniform_bytes) =
                resources.finish_legacy(queue, legacy, &mut uploads, arena.as_mut())?;
            plan.set_legacy_counts(slot, run_id_bytes, uniform_bytes)?;
        }
        #[cfg(feature = "experimental-depth")]
        if skip_legacy {
            plan.note_skipped_instanced();
        }
        for (index, request) in paths.iter().enumerate() {
            let slot = plan.path_slot(index)?;
            self.prepare_curve_request(device, queue, target, request, slot, &mut plan)?;
        }
        #[cfg(feature = "experimental-depth")]
        {
            probe.legacy = probe_at.elapsed();
            probe_at = std::time::Instant::now();
        }
        #[cfg(feature = "experimental-depth")]
        let mut descriptor_bytes = 0_u64;
        #[cfg(not(feature = "experimental-depth"))]
        let descriptor_bytes = 0_u64;
        #[cfg(feature = "experimental-depth")]
        if instancing == super::super::LineInstancing::On
            && self.arena.is_some()
            && plan.has_instances()
        {
            self.upload_instances(device, queue, plan.frame_id(), plan.instances())?;
            descriptor_bytes = self
                .instanced
                .as_ref()
                .map_or(0, |state| state.last_upload_bytes());
        }
        // The arena owns the merged point upload. Emitting it here, after every
        // request has recorded its payload, keeps one span per legal run of
        // owned bytes instead of one per line.
        let mut merged_spans = 0_u64;
        let mut merged_gap_bytes = 0_u64;
        if let Some(arena) = self.arena.as_mut()
            && arena.merge_points()
        {
            let points = arena.points().clone();
            let mut uploads = self.uploads.borrow_mut();
            arena.for_each_merged_point_span(|offset, bytes| {
                merged_spans += 1;
                uploads.write_sourced(queue, &points, offset, bytes, UploadSource::ArenaPoints);
            });
            drop(uploads);
            merged_gap_bytes = arena.merged_gap_bytes();
        }
        #[cfg(feature = "experimental-depth")]
        {
            probe.upload = probe_at.elapsed();
            probe_at = std::time::Instant::now();
        }
        // Every request has run, so the collector's counts are final.
        let (upload_calls, copy_commands, uploaded_bytes) = {
            let uploads = self.uploads.borrow();
            (
                uploads.write_count(),
                uploads.copy_count(),
                uploads.recorded_bytes(),
            )
        };
        plan.set_upload_counts(upload_calls, copy_commands);
        plan.set_merged_point_counts(merged_spans, merged_gap_bytes);
        // Requested bytes are what the plan asked for; uploaded bytes are what
        // the flush would copy, including owned bytes a merge pulled in. The
        // instanced descriptors are recorded after the request loop, so they
        // are added here instead of by `push`.
        let requested = plan.requested_bytes().saturating_add(descriptor_bytes);
        plan.set_byte_account(requested, uploaded_bytes);
        #[cfg(feature = "experimental-depth")]
        {
            probe.finish = probe_at.elapsed();
            plan.set_prepare_probe(probe);
        }
        // Hand the vectors back for the next frame. They are empty of live
        // values here, so returning them costs a move.
        self.frame_scratch.pending = pending;
        self.frame_scratch.resolved = resolved;
        #[cfg(feature = "experimental-depth")]
        {
            self.frame_scratch.batch = batch_scratch;
        }
        Ok(plan)
    }

    fn prepare_curve_request(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        request: &CurveRenderRequest<'_>,
        slot: u32,
        plan: &mut LineFramePlan,
    ) -> Result<(), LineError> {
        request.appearance.validate()?;
        let path = request.path;
        let style = path.style();
        if !style.visible || style.width_points == 0.0 {
            return Ok(());
        }
        check_style_alpha(style.color[3], plan.alpha_mode())?;
        let width_px = request.view.width_px(style.width_points)?;
        if width_px == 0.0 {
            return Ok(());
        }
        let id = path.id();
        if !self.paths.contains_key(&id) {
            self.ensure_curve_pipelines(device)?;
            let compute_layout = self
                .curve_pipelines
                .as_ref()
                .map(|pipelines| pipelines.compute_layout.clone())
                .ok_or(LineError::InvalidConfiguration {
                    name: "curve pipelines",
                })?;
            let resources = CurveResources::new(
                request.limits,
                &self.pipelines.bind_group_layout,
                &compute_layout,
            )?;
            self.paths.insert(id, resources);
        }
        let resources = self
            .paths
            .get_mut(&id)
            .ok_or(LineError::InvalidConfiguration {
                name: "curve resource",
            })?;
        let mut uploads = self.uploads.borrow_mut();
        let update = resources.update(
            device,
            queue,
            &mut uploads,
            CurveUpdateInput {
                path,
                view: &request.view,
                appearance: request.appearance,
                tolerance: request.tolerance,
                limits: request.limits,
                width_px,
                target,
            },
        )?;
        if update.is_empty() {
            return Ok(());
        }
        plan.push_curve(slot, update);
        Ok(())
    }

    /// Prepare one line request and record its uploads.
    ///
    /// The returned update is what the plan pushes for this slot; `None` means
    /// the request prepared nothing and the slot stays empty. The slot
    /// reference is returned even when the request prepared nothing, so the
    /// legacy pass never resolves an id a second time.
    #[allow(clippy::too_many_arguments)]
    fn prepare_line_geometry(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        mode: FrameAlphaMode,
        request: &LineRenderRequest<'_>,
        reference: Option<LineSlotRef>,
        runs: &mut Vec<Range<u32>>,
    ) -> Result<(Option<PendingLineUpdate>, Option<LineSlotRef>), LineError> {
        let line = request.line;
        request.appearance.validate()?;
        let style = line.style();
        if !style.visible || style.width_points == 0.0 {
            return Ok((None, None));
        }
        check_style_alpha(style.color[3], mode)?;
        if request.dash.is_some() {
            self.ensure_dash_pipelines(device)?;
        }
        let dash_layouts = self
            .dash_pipelines
            .as_ref()
            .map(|pipelines| pipelines.layouts.clone());
        let width_px = request.view.width_px(style.width_points)?;
        if width_px == 0.0 {
            return Ok((None, None));
        }
        let reference = reference.ok_or(LineError::InvalidConfiguration {
            name: "line resource handle",
        })?;
        let frame_id = self.frame_id;
        let Self {
            lines,
            arena,
            uploads,
            ..
        } = self;
        let resources = lines
            .get_mut(reference)
            .ok_or(LineError::InvalidConfiguration {
                name: "line resource",
            })?;
        let mut uploads = uploads.borrow_mut();
        let mut update = resources.update_geometry(
            device,
            queue,
            &mut uploads,
            arena.as_mut(),
            frame_id,
            LineUpdateInput {
                line,
                view: &request.view,
                appearance: request.appearance,
                dash: request.dash,
                dash_layouts: dash_layouts.as_ref(),
                width_px,
                target,
            },
            runs,
        )?;
        if update.update.plan.point_count == 0 {
            return Ok((None, Some(reference)));
        }
        if self.indices.is_none()
            && request.dash.is_none()
            && update
                .update
                .runs
                .iter()
                .any(super::super::indexed::eligible)
        {
            self.indices = Some(super::super::indexed::create(device)?);
            update.update.buffer_creations += 1;
        }
        Ok((Some(update), Some(reference)))
    }
}

/// Historical frame metadata: lines first, then paths, no clip.
fn legacy_slots(line_count: usize, path_count: usize) -> Result<Vec<FrameSlot>, LineError> {
    let total = line_count
        .checked_add(path_count)
        .ok_or(LineError::InvalidConfiguration {
            name: "frame slot count",
        })?;
    if total > u32::MAX as usize {
        return Err(LineError::LimitExceeded {
            resource: "frame slots",
            required: total as u64,
            limit: u64::from(u32::MAX),
        });
    }
    let mut slots = Vec::with_capacity(total);
    for index in 0..line_count {
        let slot = index as u32;
        slots.push(FrameSlot {
            slot,
            target: FrameTarget::Line(slot),
            zorder: 0.0,
            insertion_index: u64::from(slot),
            clip: None,
        });
    }
    for index in 0..path_count {
        let slot = (line_count + index) as u32;
        slots.push(FrameSlot {
            slot,
            target: FrameTarget::Path(index as u32),
            zorder: 0.0,
            insertion_index: u64::from(slot),
            clip: None,
        });
    }
    Ok(slots)
}

fn validate_request_set(
    requests: &[LineRenderRequest<'_>],
    paths: &[CurveRenderRequest<'_>],
    scratch: &mut IdScratch,
) -> Result<(), LineError> {
    // Duplicate detection sorts a reused buffer instead of building two sets.
    // A dense frame passes every line id through this check, and a sort over a
    // contiguous `u64` slice costs less than a set insert and a hash per id.
    scratch.lines.clear();
    scratch
        .lines
        .extend(requests.iter().map(|request| request.line.id().value()));
    scratch.lines.sort_unstable();
    if scratch.lines.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(LineError::InvalidConfiguration {
            name: "duplicate line id",
        });
    }
    scratch.paths.clear();
    scratch
        .paths
        .extend(paths.iter().map(|request| request.path.id().value()));
    scratch.paths.sort_unstable();
    if scratch.paths.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(LineError::InvalidConfiguration {
            name: "duplicate path id",
        });
    }
    if paths.iter().any(|request| request.dash.is_some()) {
        return Err(LineError::Unsupported {
            feature: "dash curve path",
        });
    }
    Ok(())
}

/// Reused id buffers for the per-frame duplicate check.
#[derive(Default)]
pub(crate) struct IdScratch {
    lines: Vec<u64>,
    paths: Vec<u64>,
}

/// Apply the frame's alpha policy to one visible request.
fn check_style_alpha(alpha: f32, mode: FrameAlphaMode) -> Result<(), LineError> {
    match mode {
        FrameAlphaMode::Opaque => {
            if alpha == 1.0 {
                Ok(())
            } else {
                Err(LineError::UnsupportedTransparency)
            }
        }
        FrameAlphaMode::Experimental => {
            if alpha.is_finite() && (0.0..=1.0).contains(&alpha) {
                Ok(())
            } else {
                Err(LineError::InvalidAlpha { alpha })
            }
        }
    }
}

/// Static request checks that must fail before any resident state changes.
fn preflight_requests(
    requests: &[LineRenderRequest<'_>],
    paths: &[CurveRenderRequest<'_>],
    mode: FrameAlphaMode,
) -> Result<(), LineError> {
    for request in requests {
        request.appearance.validate()?;
        let style = request.line.style();
        if !style.visible || style.width_points == 0.0 {
            continue;
        }
        check_style_alpha(style.color[3], mode)?;
        request.view.width_px(style.width_points)?;
    }
    for request in paths {
        request.appearance.validate()?;
        let style = request.path.style();
        if !style.visible || style.width_points == 0.0 {
            continue;
        }
        check_style_alpha(style.color[3], mode)?;
        request.view.width_px(style.width_points)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{FrameAlphaMode, check_style_alpha};
    use crate::render::primitives::stroke::LineError;

    #[test]
    fn opaque_policy_rejects_non_unit_alpha() {
        assert!(check_style_alpha(1.0, FrameAlphaMode::Opaque).is_ok());
        assert!(matches!(
            check_style_alpha(0.5, FrameAlphaMode::Opaque),
            Err(LineError::UnsupportedTransparency)
        ));
    }

    #[test]
    fn experimental_policy_accepts_finite_unit_interval_alpha() {
        assert!(check_style_alpha(0.0, FrameAlphaMode::Experimental).is_ok());
        assert!(check_style_alpha(0.25, FrameAlphaMode::Experimental).is_ok());
        assert!(check_style_alpha(1.0, FrameAlphaMode::Experimental).is_ok());
    }

    #[test]
    fn experimental_policy_rejects_non_finite_or_out_of_range_alpha() {
        assert!(matches!(
            check_style_alpha(f32::NAN, FrameAlphaMode::Experimental),
            Err(LineError::InvalidAlpha { .. })
        ));
        assert!(matches!(
            check_style_alpha(1.5, FrameAlphaMode::Experimental),
            Err(LineError::InvalidAlpha { .. })
        ));
        assert!(matches!(
            check_style_alpha(-0.1, FrameAlphaMode::Experimental),
            Err(LineError::InvalidAlpha { .. })
        ));
    }
}
