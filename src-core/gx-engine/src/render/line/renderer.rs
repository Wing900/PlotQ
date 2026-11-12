//! Resident line/path ownership and frame command orchestration.
mod diagnostics;
use super::curve::{CurvePipelines, CurveResources, CurveUpdateInput};
use super::dash::pipeline::DashPipelines;
use super::draw_ranges::{round_pass_ranges, vertex_range};
use super::pipeline::LinePipelines;
use super::resources::{LineResources, LineUpdateInput};
use super::{
    CurveRenderRequest, LineCap, LineCapabilities, LineError, LineFramePlan, LineJoin,
    LineRenderRequest, LineTargetInfo, curve, dash, pipeline,
};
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
    pub fn prepare_frame_with_paths(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
    ) -> Result<LineFramePlan, LineError> {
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
        let frame_id = self
            .frame_id
            .checked_add(1)
            .ok_or(LineError::LimitExceeded {
                resource: "frame id",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        self.frame_id = frame_id;
        let mut plan = LineFramePlan::new(frame_id);
        for request in requests {
            self.prepare_request(device, queue, target, request, &mut plan)?;
        }
        for request in paths {
            self.prepare_curve_request(device, queue, target, request, &mut plan)?;
        }
        Ok(plan)
    }

    fn prepare_curve_request(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        request: &CurveRenderRequest<'_>,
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
        plan.push_curve(update);
        Ok(())
    }

    fn prepare_request(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: LineTargetInfo,
        request: &LineRenderRequest<'_>,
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
        plan.push(id, update);
        Ok(())
    }

    /// Validate that a frame plan still belongs to the current generation.
    ///
    /// This is the same check used by [`Self::encode`] and is exposed for
    /// diagnostics and regression callers.
    pub fn validate_plan(&self, plan: &LineFramePlan) -> Result<(), LineError> {
        check_frame_id(plan.frame_id(), self.frame_id)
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

    /// Encode all prepared line draws into an existing render pass.
    ///
    /// The pass is owned by the caller and already contains the frame's single
    /// clear. This method does not clear, resolve, submit or present. A plan
    /// prepared before a newer prepare call or resource removal returns
    /// [`LineError::StaleFramePlan`]. Dash lines require a prior
    /// [`Self::encode_compute`] call.
    pub fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.validate_plan(plan)?;
        for item in plan.items() {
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
                continue;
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
        }
        for item in plan.curve_items() {
            let resources = self
                .paths
                .get(&item.id)
                .ok_or(LineError::InvalidConfiguration {
                    name: "curve resource",
                })?;
            resources.encode_render(pass, &self.pipelines, item.cap, item.join, item.cap_count)?;
        }
        Ok(())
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
