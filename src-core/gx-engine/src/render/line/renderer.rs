//! Resident line/path ownership and frame command orchestration.
mod diagnostics;
use super::curve::{CurvePipelines, CurveResources, CurveUpdateInput};
use super::dash::pipeline::DashPipelines;
use super::draw_ranges::{round_pass_ranges, vertex_range};
use super::frame::{DrawTarget, LineFramePlan, PlannedCurve, PlannedLine, check_plan_binding};
use super::pipeline::LinePipelines;
use super::resources::{LineResources, LineUpdateInput};
use super::{
    CurveRenderRequest, LineCap, LineCapabilities, LineError, LineJoin, LineRenderRequest,
    LineTargetInfo, curve, dash, pipeline,
};
use crate::draw::clip::{ClipTarget, ScissorAction};
use crate::draw::frame::{FrameError, FrameSlot, FrameTarget, plan_frame};
use crate::model::{LineId, PathId};
use std::collections::{HashMap, HashSet};

/// Stateful line entry point. It owns pipelines and per-line resident resources,
/// never a window, device or queue.
///
/// Resident resources are keyed by the model's stable `LineId`. Reusing one ID
/// for a different line object requires `remove_line` first.
pub struct LineRenderer {
    pipelines: LinePipelines,
    dash_pipelines: Option<DashPipelines>,
    curve_pipelines: Option<CurvePipelines>,
    format: wgpu::TextureFormat,
    sample_count: u32,
    target: Option<LineTargetInfo>,
    frame_id: u64,
    lines: HashMap<LineId, LineResources>,
    paths: HashMap<PathId, CurveResources>,
}

impl LineRenderer {
    /// Create pipelines for one target format and sample count.
    ///
    /// Validation errors from WGSL or pipeline creation are captured and
    /// returned as [`LineError::Pipeline`].
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, LineError> {
        if sample_count != 1 && sample_count != 4 {
            return Err(LineError::Unsupported {
                feature: "sample count other than 1 or 4",
            });
        }
        Ok(Self {
            pipelines: pipeline::create_pipelines(device, format, sample_count)?,
            dash_pipelines: None,
            curve_pipelines: None,
            format,
            sample_count,
            target: None,
            frame_id: 0,
            lines: HashMap::new(),
            paths: HashMap::new(),
        })
    }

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

    /// Return the explicit capability matrix for this revision.
    pub const fn capabilities() -> LineCapabilities {
        LineCapabilities::CURRENT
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
    pub fn prepare_frame_unified(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<LineFramePlan, LineError> {
        self.check_target(target)?;
        validate_request_set(requests, paths)?;
        let clip_target = ClipTarget::new(target.width, target.height).map_err(FrameError::Clip)?;
        let frame = plan_frame(clip_target, requests.len(), paths.len(), slots)?;
        preflight_requests(requests, paths)?;
        self.sync_target(target)?;
        let frame_id = self
            .frame_id
            .checked_add(1)
            .ok_or(LineError::LimitExceeded {
                resource: "frame id",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        self.frame_id = frame_id;
        let mut plan = LineFramePlan::new(frame_id, target, frame);
        for (index, request) in requests.iter().enumerate() {
            let slot = plan.line_slot(index)?;
            self.prepare_request(device, queue, target, request, slot, &mut plan)?;
        }
        for (index, request) in paths.iter().enumerate() {
            let slot = plan.path_slot(index)?;
            self.prepare_curve_request(device, queue, target, request, slot, &mut plan)?;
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
        if style.color[3] != 1.0 {
            return Err(LineError::UnsupportedTransparency);
        }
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
        let update = resources.update(
            device,
            queue,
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

    fn prepare_request(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        request: &LineRenderRequest<'_>,
        slot: u32,
        plan: &mut LineFramePlan,
    ) -> Result<(), LineError> {
        let line = request.line;
        request.appearance.validate()?;
        let style = line.style();
        if !style.visible || style.width_points == 0.0 {
            return Ok(());
        }
        if style.color[3] != 1.0 {
            return Err(LineError::UnsupportedTransparency);
        }
        if request.dash.is_some() {
            self.ensure_dash_pipelines(device)?;
        }
        let dash_layouts = self
            .dash_pipelines
            .as_ref()
            .map(|pipelines| pipelines.layouts.clone());
        let width_px = request.view.width_px(style.width_points)?;
        if width_px == 0.0 {
            return Ok(());
        }
        let id = line.id();
        if !self.lines.contains_key(&id) {
            self.lines
                .insert(id, LineResources::new(&self.pipelines.bind_group_layout));
        }
        let resources = self
            .lines
            .get_mut(&id)
            .ok_or(LineError::InvalidConfiguration {
                name: "line resource",
            })?;
        let update = resources.update(
            device,
            queue,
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
        if update.runs.is_empty() || update.plan.point_count == 0 {
            return Ok(());
        }
        plan.push(slot, id, update);
        Ok(())
    }

    /// Tell the renderer that the outer target size changed.
    ///
    /// A different size invalidates older plans and updates the size later
    /// plans must match. The sample count is fixed by the created pipelines.
    pub fn set_target(&mut self, target: LineTargetInfo) -> Result<(), LineError> {
        self.sync_target(target)
    }

    fn check_target(&self, target: LineTargetInfo) -> Result<(), LineError> {
        if target.width == 0 || target.height == 0 {
            return Err(LineError::InvalidConfiguration {
                name: "target size",
            });
        }
        if target.sample_count != self.sample_count {
            return Err(LineError::TargetMismatch {
                expected: self.sample_count,
                actual: target.sample_count,
            });
        }
        Ok(())
    }

    fn sync_target(&mut self, target: LineTargetInfo) -> Result<(), LineError> {
        self.check_target(target)?;
        if self.target != Some(target) {
            self.target = Some(target);
            self.frame_id = self.frame_id.wrapping_add(1);
        }
        Ok(())
    }

    /// Validate that a frame plan still belongs to the current generation and
    /// target size.
    ///
    /// This is the same check used by [`Self::encode`] and is exposed for
    /// diagnostics and regression callers.
    pub fn validate_plan(&self, plan: &LineFramePlan) -> Result<(), LineError> {
        let current = self.target.ok_or(LineError::InvalidConfiguration {
            name: "renderer target",
        })?;
        check_plan_binding(plan.frame_id(), self.frame_id, plan.target(), current)
    }

    /// Encode dash phase scans and tessellation before the render pass.
    ///
    /// Solid-only plans encode nothing. Dash plans must call this once after
    /// [`Self::prepare_frame`] and before [`Self::encode`]; the render entry
    /// point rejects a plan whose dash compute has not been encoded. The
    /// compute passes are part of the caller's command encoder and submission.
    pub fn encode_compute(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.validate_plan(plan)?;
        if !plan.curve_items().is_empty() {
            let Self {
                curve_pipelines,
                paths,
                ..
            } = self;
            let pipelines = curve_pipelines
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "curve pipelines",
                })?;
            for item in plan.curve_items() {
                let resources = paths
                    .get_mut(&item.id)
                    .ok_or(LineError::InvalidConfiguration {
                        name: "curve resource",
                    })?;
                resources.encode_compute(encoder, pipelines)?;
            }
        }
        if !plan.items().iter().any(|item| item.dash) {
            return Ok(());
        }
        let Self {
            dash_pipelines,
            lines,
            ..
        } = self;
        let pipelines = dash_pipelines
            .as_ref()
            .ok_or(LineError::InvalidConfiguration {
                name: "dash pipelines",
            })?;
        for item in plan.items() {
            if !item.dash {
                continue;
            }
            let resources = lines
                .get_mut(&item.id)
                .ok_or(LineError::InvalidConfiguration {
                    name: "line resource",
                })?;
            let dash = resources
                .dash_mut()
                .ok_or(LineError::InvalidConfiguration {
                    name: "dash resource",
                })?;
            dash.encode_compute(encoder, pipelines)?;
        }
        Ok(())
    }

    /// Encode all prepared draws into an existing render pass.
    ///
    /// The pass is owned by the caller and already contains the frame's single
    /// clear. This method does not clear, resolve, submit or present. Drawing
    /// follows the plan's ordered slots; each slot applies its resolved clip
    /// action first, so `Unclipped` restores the full-target scissor and
    /// `Empty` skips the slot without touching the scissor. One Artist's
    /// segment, join, cap, dash and curve sub-passes stay contiguous.
    ///
    /// A plan prepared before a newer prepare call, a target change, a resource
    /// removal or a clear returns [`LineError::StaleFramePlan`] or
    /// [`LineError::PlanTargetMismatch`]. Dash lines require a prior
    /// [`Self::encode_compute`] call.
    pub fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.validate_plan(plan)?;
        for (draw_index, slot) in plan.ordered_slots().iter().enumerate() {
            match plan.clip_action(draw_index, *slot)? {
                ScissorAction::SkipDraw => continue,
                ScissorAction::Set(rect) => {
                    let (x, y, width, height) = rect.as_wgpu_tuple();
                    pass.set_scissor_rect(x, y, width, height);
                }
            }
            match plan.prepared(*slot) {
                Some(DrawTarget::Line(index)) => {
                    let item = plan
                        .items()
                        .get(index)
                        .ok_or(LineError::InvalidConfiguration { name: "line item" })?;
                    self.encode_line(pass, item)?;
                }
                Some(DrawTarget::Curve(index)) => {
                    let item = plan
                        .curve_items()
                        .get(index)
                        .ok_or(LineError::InvalidConfiguration { name: "curve item" })?;
                    self.encode_curve(pass, item)?;
                }
                None => {}
            }
        }
        Ok(())
    }

    fn encode_line(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        item: &PlannedLine,
    ) -> Result<(), LineError> {
        let resources = self
            .lines
            .get(&item.id)
            .ok_or(LineError::InvalidConfiguration {
                name: "line resource",
            })?;
        let bind_group = resources
            .bind_group()
            .ok_or(LineError::InvalidConfiguration {
                name: "line bind group",
            })?;
        if item.dash {
            let pipelines =
                self.dash_pipelines
                    .as_ref()
                    .ok_or(LineError::InvalidConfiguration {
                        name: "dash pipelines",
                    })?;
            let dash = resources.dash().ok_or(LineError::InvalidConfiguration {
                name: "dash resource",
            })?;
            dash.encode_render(pass, pipelines)?;
            return Ok(());
        }
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_pipeline(&self.pipelines.segment);
        for run in &item.runs {
            pass.draw(vertex_range(run.start, run.end)?, 0..1);
        }
        if item.join != LineJoin::Round {
            pass.set_pipeline(&self.pipelines.join);
            for run in &item.runs {
                pass.draw(vertex_range(run.start, run.end)?, 0..1);
            }
        }
        if item.cap == LineCap::Round || item.join == LineJoin::Round {
            let ranges = round_pass_ranges(&item.runs, item.cap, item.join, item.arc_segments)?;
            if item.cap == LineCap::Round && !ranges.caps.is_empty() {
                pass.set_pipeline(&self.pipelines.disc_cap);
                for range in ranges.caps {
                    pass.draw(range, 0..1);
                }
            }
            if item.join == LineJoin::Round && !ranges.joins.is_empty() {
                pass.set_pipeline(&self.pipelines.disc_join);
                for range in ranges.joins {
                    pass.draw(range, 0..1);
                }
            }
        }
        Ok(())
    }

    fn encode_curve(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        item: &PlannedCurve,
    ) -> Result<(), LineError> {
        let resources = self
            .paths
            .get(&item.id)
            .ok_or(LineError::InvalidConfiguration {
                name: "curve resource",
            })?;
        resources.encode_render(pass, &self.pipelines, item.cap, item.join, item.cap_count)
    }

    /// Drop resident resources for one line. Returns whether an entry existed.
    pub fn remove_line(&mut self, id: LineId) -> bool {
        let removed = self.lines.remove(&id).is_some();
        if removed {
            self.frame_id = self.frame_id.wrapping_add(1);
        }
        removed
    }

    /// Drop resident resources for one path. Returns whether an entry existed.
    pub fn remove_path(&mut self, id: PathId) -> bool {
        let removed = self.paths.remove(&id).is_some();
        if removed {
            self.frame_id = self.frame_id.wrapping_add(1);
        }
        removed
    }

    /// Drop all resident line and path resources.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.paths.clear();
        self.frame_id = self.frame_id.wrapping_add(1);
    }

    /// Number of lines with resident CPU/GPU state.
    pub fn resident_line_count(&self) -> usize {
        self.lines.len()
    }

    /// Number of curve paths with resident CPU/GPU state.
    pub fn resident_path_count(&self) -> usize {
        self.paths.len()
    }
}

pub(super) fn check_frame_id(prepared: u64, current: u64) -> Result<(), LineError> {
    if prepared == current {
        Ok(())
    } else {
        Err(LineError::StaleFramePlan { prepared, current })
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

/// Static request checks that must fail before any resident state changes.
fn preflight_requests(
    requests: &[LineRenderRequest<'_>],
    paths: &[CurveRenderRequest<'_>],
) -> Result<(), LineError> {
    for request in requests {
        request.appearance.validate()?;
        let style = request.line.style();
        if !style.visible || style.width_points == 0.0 {
            continue;
        }
        if style.color[3] != 1.0 {
            return Err(LineError::UnsupportedTransparency);
        }
        request.view.width_px(style.width_points)?;
    }
    for request in paths {
        request.appearance.validate()?;
        let style = request.path.style();
        if !style.visible || style.width_points == 0.0 {
            continue;
        }
        if style.color[3] != 1.0 {
            return Err(LineError::UnsupportedTransparency);
        }
        request.view.width_px(style.width_points)?;
    }
    Ok(())
}
