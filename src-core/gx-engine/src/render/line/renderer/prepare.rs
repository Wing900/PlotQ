//! Request validation, preparation and resident resource updates.
use super::super::curve::{CurveResources, CurveUpdateInput};
use super::super::frame::FrameAlphaMode;
use super::super::resources::{LineResources, LineUpdateInput, POINT_ALIGN, PendingLineUpdate};
use super::super::{
    CurveRenderRequest, LineError, LineFramePlan, LineRenderRequest, LineTargetInfo, curve, dash,
};
use super::LineRenderer;
use crate::draw::clip::ClipTarget;
use crate::draw::frame::{FrameError, FrameSlot, FrameTarget, plan_frame};
use crate::render::upload::{FrameToken, UploadSource};
use std::collections::HashSet;

/// Target and alpha policy for one prepare call.
#[derive(Clone, Copy)]
struct PrepareTarget {
    target: LineTargetInfo,
    mode: FrameAlphaMode,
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
            },
            requests,
            paths,
            slots,
        )
    }

    /// Prepare a frame for an experimental alpha route.
    ///
    /// This is the only alpha-enabled prepare entry. It accepts finite style
    /// alpha in `0..=1`; the default entry keeps rejecting any alpha other than
    /// `1.0`. The choice is per call and leaves no global state, so a later
    /// normal frame is unaffected. A plan from this entry is rejected by
    /// [`Self::encode`] and must be encoded per slot through the coverage or
    /// depth interface.
    ///
    /// Static metadata validation and failure semantics match
    /// [`Self::prepare_frame_unified`].
    #[cfg(any(feature = "experimental-composite", feature = "experimental-depth"))]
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
        prepare: PrepareTarget,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<LineFramePlan, LineError> {
        let PrepareTarget { target, mode } = prepare;
        self.check_target(target)?;
        validate_request_set(requests, paths)?;
        let clip_target = ClipTarget::new(target.width, target.height).map_err(FrameError::Clip)?;
        let frame = plan_frame(clip_target, requests.len(), paths.len(), slots)?;
        preflight_requests(requests, paths, mode)?;
        let frame_id = self.next_frame_id(target)?;
        self.target = Some(target);
        self.frame_id = frame_id;
        self.submission.clear_computed();
        self.uploads
            .borrow_mut()
            .begin_frame(FrameToken::new(frame_id), device, queue);
        if let Some(arena) = self.arena.as_mut() {
            arena.recycle_confirmed();
            arena.begin_frame();
        }
        if self.arena.is_some() {
            // Reserve the ranges this frame will bump-allocate before any
            // upload is recorded. A request that already holds a range large
            // enough for its input point count reuses it, so only the rest are
            // counted. Prepared point counts never exceed the input counts, so
            // a successful reserve rules out a growth in the middle of the
            // request loop.
            let mut points = 0_u64;
            let mut slots = 0_u64;
            for request in requests {
                let style = request.line.style();
                if !style.visible || style.width_points == 0.0 || request.dash.is_some() {
                    continue;
                }
                let need =
                    (request.line.data().points().len() as u64).next_multiple_of(POINT_ALIGN);
                let reuses = self
                    .lines
                    .get(&request.line.id())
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
        let mut plan = LineFramePlan::new(
            self.instance,
            frame_id,
            target,
            mode,
            frame,
            self.instancing,
        );
        // The instanced decision runs after the request loop, so the plan can
        // name the exact upload spans a batch makes unnecessary. The loop below
        // records only geometry and point payloads; the per-artist uniform and
        // run-id writes are recorded afterwards, for the slots the batch does
        // not draw. Recording a write only to drop it costs the same as
        // recording one the frame keeps, so the skip has to happen here.
        let mut pending = Vec::with_capacity(requests.len());
        for (index, request) in requests.iter().enumerate() {
            let slot = plan.line_slot(index)?;
            let update = self.prepare_line_geometry(device, queue, target, mode, request, slot)?;
            match update {
                Some(update) => {
                    plan.push_geometry(slot, request.line.id(), update.update);
                    pending.push(Some((slot, update.legacy)));
                }
                None => pending.push(None),
            }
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
        let skip_legacy = self.skip_legacy_uniforms && mode == FrameAlphaMode::Experimental;
        #[cfg(feature = "experimental-depth")]
        if self.instancing == super::super::LineInstancing::On && self.arena.is_some() {
            plan.build_instances();
            if skip_legacy {
                // The skipped writes never reach the GPU, so the lines that
                // would have recorded them must stop claiming that residency.
                // Without this, a later frame that draws the same slot per
                // artist would see an unchanged key and skip the re-upload the
                // legacy encoder needs.
                let ids = plan.instanced_line_ids();
                for id in ids {
                    if let Some(resources) = self.lines.get_mut(id) {
                        resources.invalidate_legacy_residency();
                    }
                }
            }
        }
        for (index, request) in requests.iter().enumerate() {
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
            let id = request.line.id();
            let Self {
                lines,
                arena,
                uploads,
                ..
            } = self;
            let resources = lines.get_mut(&id).ok_or(LineError::InvalidConfiguration {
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
        let mut descriptor_bytes = 0_u64;
        #[cfg(not(feature = "experimental-depth"))]
        let descriptor_bytes = 0_u64;
        #[cfg(feature = "experimental-depth")]
        if self.instancing == super::super::LineInstancing::On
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
    /// the request prepared nothing and the slot stays empty.
    fn prepare_line_geometry(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        mode: FrameAlphaMode,
        request: &LineRenderRequest<'_>,
        _slot: u32,
    ) -> Result<Option<PendingLineUpdate>, LineError> {
        let line = request.line;
        request.appearance.validate()?;
        let style = line.style();
        if !style.visible || style.width_points == 0.0 {
            return Ok(None);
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
            return Ok(None);
        }
        let id = line.id();
        if !self.lines.contains_key(&id) {
            self.lines.insert(
                id,
                LineResources::new(&self.pipelines.bind_group_layout, self.arena.is_some()),
            );
        }
        let frame_id = self.frame_id;
        let Self {
            lines,
            arena,
            uploads,
            ..
        } = self;
        let resources = lines.get_mut(&id).ok_or(LineError::InvalidConfiguration {
            name: "line resource",
        })?;
        let mut uploads = uploads.borrow_mut();
        let update = resources.update_geometry(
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
        )?;
        if update.update.runs.is_empty() || update.update.plan.point_count == 0 {
            return Ok(None);
        }
        Ok(Some(update))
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
) -> Result<(), LineError> {
    let mut seen = HashSet::new();
    for request in requests {
        if !seen.insert(request.line.id()) {
            return Err(LineError::InvalidConfiguration {
                name: "duplicate line id",
            });
        }
    }
    let mut seen_paths = HashSet::new();
    for request in paths {
        if request.dash.is_some() {
            return Err(LineError::Unsupported {
                feature: "dash curve path",
            });
        }
        if !seen_paths.insert(request.path.id()) {
            return Err(LineError::InvalidConfiguration {
                name: "duplicate path id",
            });
        }
    }
    Ok(())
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
    use crate::render::line::LineError;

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
