//! Resident line/path ownership and frame command orchestration.
mod compute;
mod diagnostics;
mod prepare;
use super::curve::{CurvePending, CurvePipelines, CurveResources};
use super::dash::DashPending;
use super::dash::pipeline::DashPipelines;
use super::draw_ranges::{round_pass_ranges, vertex_range};
use super::frame::{
    DrawTarget, FrameAlphaMode, LineEncodeStats, LineFramePlan, LineRendererInstance, PlannedCurve,
    PlannedLine, check_plan_binding,
};
use super::pipeline::LinePipelines;
use super::resources::LineResources;
use super::{
    LineCap, LineCapabilities, LineError, LineJoin, LineTargetInfo, SlotEncode, SlotEncodeOutcome,
    pipeline,
};
use crate::draw::clip::{ScissorAction, ScissorRect};
use crate::model::{LineId, PathId};
use crate::render::upload::FrameUploads;
use compute::ComputeSubmission;
use std::cell::RefCell;
use std::collections::HashMap;

/// Compute one frame encoded into a command buffer that has not been submitted
/// yet.
///
/// The record is the abort side of the submit protocol: dropping the encoder
/// without a submit must restore exactly the passes this frame encoded, while
/// caches from earlier submitted frames stay resident.
#[derive(Debug, Default)]
struct PendingCompute {
    frame_id: u64,
    dash: Vec<(LineId, DashPending)>,
    curves: Vec<(PathId, CurvePending)>,
}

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
    instance: LineRendererInstance,
    submission: ComputeSubmission,
    lines: HashMap<LineId, LineResources>,
    paths: HashMap<PathId, CurveResources>,
    uploads: RefCell<FrameUploads>,
}

/// Stroke stages selected for one encode call.
enum Stages<'a> {
    Color {
        line: &'a LinePipelines,
        dash: Option<&'a DashPipelines>,
    },
    // The coverage frame loop is the only caller.
    #[cfg(feature = "experimental-composite")]
    Coverage(&'a CoverageStages),
}

impl Stages<'_> {
    fn line(&self) -> &LinePipelines {
        match self {
            Self::Color { line, .. } => line,
            #[cfg(feature = "experimental-composite")]
            Self::Coverage(stages) => &stages.line,
        }
    }

    fn dash(&self) -> Option<&DashPipelines> {
        match self {
            Self::Color { dash, .. } => *dash,
            #[cfg(feature = "experimental-composite")]
            Self::Coverage(stages) => stages.dash.as_ref(),
        }
    }
}

/// Coverage-space stroke stages built from D's coverage pipelines.
///
/// The four solid stages reuse `LineRenderer`'s stroke bind-group layout, and
/// the dash stage reuses its dash render layout, so the artist's existing bind
/// groups and resident buffers bind unchanged. Build once per frame after
/// prepare and reuse for every slot; the struct holds cheap wgpu handle clones.
#[cfg(feature = "experimental-composite")]
pub(crate) struct CoverageStages {
    line: LinePipelines,
    dash: Option<DashPipelines>,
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
            instance: LineRendererInstance::allocate(),
            submission: ComputeSubmission::default(),
            lines: HashMap::new(),
            paths: HashMap::new(),
            uploads: RefCell::new(FrameUploads::new()),
        })
    }

    /// Return the explicit capability matrix for this revision.
    pub const fn capabilities() -> LineCapabilities {
        LineCapabilities::CURRENT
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
            self.submission.clear_computed();
        }
        Ok(())
    }

    /// Next generation id without mutating renderer state.
    ///
    /// A target change advances the id once before the prepare increment, so a
    /// plan prepared for the old size cannot pass the generation check even if
    /// its stored target were ignored.
    fn next_frame_id(&self, target: LineTargetInfo) -> Result<u64, LineError> {
        let mut next = if self.target == Some(target) {
            self.frame_id
        } else {
            self.frame_id.wrapping_add(1)
        };
        next = next.checked_add(1).ok_or(LineError::LimitExceeded {
            resource: "frame id",
            required: u64::MAX,
            limit: u64::MAX,
        })?;
        Ok(next)
    }

    /// Validate that a frame plan still belongs to this renderer instance, the
    /// current generation and the target size.
    ///
    /// This is the same check used by [`Self::encode`] and is exposed for
    /// diagnostics and regression callers.
    pub fn validate_plan(&self, plan: &LineFramePlan) -> Result<(), LineError> {
        let current = self.target.ok_or(LineError::InvalidConfiguration {
            name: "renderer target",
        })?;
        check_plan_binding(
            plan.renderer_instance(),
            self.instance,
            plan.frame_id(),
            self.frame_id,
            plan.target(),
            current,
        )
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
    /// A plan from another renderer returns
    /// [`LineError::PlanInstanceMismatch`]. A plan prepared before a newer
    /// prepare call, a target change, a resource removal or a clear returns
    /// [`LineError::StaleFramePlan`] or [`LineError::PlanTargetMismatch`]. A
    /// plan from the experimental alpha entry returns
    /// [`LineError::ExperimentalFrameRequiresCoverage`]. Dash lines require a
    /// prior [`Self::encode_compute`] call.
    pub fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
    ) -> Result<(), LineError> {
        self.encode_tracked(pass, plan).map(|_| ())
    }

    /// Encode all prepared draws and report actual slot and draw counts.
    ///
    /// This is the same encoding as [`Self::encode`] with observability added.
    /// `Empty`-clipped slots contribute no draw and no scissor; a prepared slot
    /// that is clipped is still reported as prepared.
    pub fn encode_tracked(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
    ) -> Result<LineEncodeStats, LineError> {
        self.validate_plan(plan)?;
        if plan.alpha_mode() == FrameAlphaMode::Experimental {
            return Err(LineError::ExperimentalFrameRequiresCoverage);
        }
        let stages = Stages::Color {
            line: &self.pipelines,
            dash: self.dash_pipelines.as_ref(),
        };
        self.encode_with_stages(pass, plan, &stages)
    }

    fn encode_with_stages(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        stages: &Stages<'_>,
    ) -> Result<LineEncodeStats, LineError> {
        let mut stats = LineEncodeStats {
            slots_total: plan.slot_count() as u64,
            ..LineEncodeStats::default()
        };
        for draw_index in 0..plan.ordered_slots().len() {
            let slot = self.encode_slot_with_stages(pass, plan, draw_index, stages, 0)?;
            stats.record(slot);
        }
        Ok(stats)
    }

    fn encode_slot_with_stages(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        draw_index: usize,
        stages: &Stages<'_>,
        tile_y: u32,
    ) -> Result<SlotEncode, LineError> {
        let len = plan.ordered_slots().len();
        let slot = plan.ordered_slots().get(draw_index).copied().ok_or(
            LineError::SlotIndexOutOfRange {
                index: draw_index,
                len,
            },
        )?;
        let action = plan.clip_action(draw_index, slot)?;
        let prepared = plan.prepared(slot);
        let mut result = SlotEncode {
            prepared: prepared.is_some(),
            outcome: SlotEncodeOutcome::Unprepared,
            scissor_set: false,
            line_draws: 0,
            curve_draws: 0,
            dash_draws: 0,
        };
        let ScissorAction::Set(rect) = action else {
            result.outcome = SlotEncodeOutcome::SkippedEmptyClip;
            return Ok(result);
        };
        // An atlas pass translates the whole slot by one integer tile origin:
        // the same origin is added to the viewport before this call.
        let tile_rect = if tile_y == 0 {
            rect
        } else {
            let y = rect
                .y()
                .checked_add(tile_y)
                .ok_or(LineError::InvalidConfiguration {
                    name: "coverage atlas tile origin",
                })?;
            ScissorRect::new(rect.x(), y, rect.width(), rect.height()).map_err(|_| {
                LineError::InvalidConfiguration {
                    name: "coverage atlas scissor",
                }
            })?
        };
        let (x, y, width, height) = tile_rect.as_wgpu_tuple();
        pass.set_scissor_rect(x, y, width, height);
        result.scissor_set = true;
        match prepared {
            Some(DrawTarget::Line(index)) => {
                let item = plan
                    .items()
                    .get(index)
                    .ok_or(LineError::InvalidConfiguration { name: "line item" })?;
                let (line_draws, dash_draws) = self.encode_line(pass, item, stages)?;
                result.line_draws = line_draws;
                result.dash_draws = dash_draws;
                result.outcome = SlotEncodeOutcome::Encoded;
            }
            Some(DrawTarget::Curve(index)) => {
                let item = plan
                    .curve_items()
                    .get(index)
                    .ok_or(LineError::InvalidConfiguration { name: "curve item" })?;
                result.curve_draws = self.encode_curve(pass, item, stages)?;
                result.outcome = SlotEncodeOutcome::Encoded;
            }
            None => {}
        }
        Ok(result)
    }

    fn encode_line(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        item: &PlannedLine,
        stages: &Stages<'_>,
    ) -> Result<(u64, u64), LineError> {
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
            let pipelines = stages.dash().ok_or(LineError::InvalidConfiguration {
                name: "dash coverage pipeline",
            })?;
            let dash = resources.dash().ok_or(LineError::InvalidConfiguration {
                name: "dash resource",
            })?;
            dash.encode_render(pass, pipelines)?;
            return Ok((0, 1));
        }
        let line = stages.line();
        let mut draws = 0_u64;
        pass.set_bind_group(0, bind_group, &[]);
        pass.set_pipeline(&line.segment);
        for run in &item.runs {
            pass.draw(vertex_range(run.start, run.end)?, 0..1);
            draws = draws.saturating_add(1);
        }
        if item.join != LineJoin::Round {
            pass.set_pipeline(&line.join);
            for run in &item.runs {
                pass.draw(vertex_range(run.start, run.end)?, 0..1);
                draws = draws.saturating_add(1);
            }
        }
        if item.cap == LineCap::Round || item.join == LineJoin::Round {
            let ranges = round_pass_ranges(&item.runs, item.cap, item.join, item.arc_segments)?;
            if item.cap == LineCap::Round && !ranges.caps.is_empty() {
                pass.set_pipeline(&line.disc_cap);
                for range in ranges.caps {
                    pass.draw(range, 0..1);
                    draws = draws.saturating_add(1);
                }
            }
            if item.join == LineJoin::Round && !ranges.joins.is_empty() {
                pass.set_pipeline(&line.disc_join);
                for range in ranges.joins {
                    pass.draw(range, 0..1);
                    draws = draws.saturating_add(1);
                }
            }
        }
        Ok((draws, 0))
    }

    fn encode_curve(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        item: &PlannedCurve,
        stages: &Stages<'_>,
    ) -> Result<u64, LineError> {
        let resources = self
            .paths
            .get(&item.id)
            .ok_or(LineError::InvalidConfiguration {
                name: "curve resource",
            })?;
        resources.encode_render(pass, stages.line(), item.cap, item.join, item.cap_count)?;
        let mut draws = 2_u64;
        if item.cap == LineCap::Round && item.cap_count > 0 {
            draws = draws.saturating_add(1);
        }
        Ok(draws)
    }

    /// Bind-group layout the solid stroke pipelines use.
    ///
    /// Coverage pipelines must be created against this layout, so every
    /// resident line/curve bind group binds to them unchanged.
    #[cfg(feature = "experimental-composite")]
    pub(crate) fn stroke_bind_group_layout(&self) -> &wgpu::BindGroupLayout {
        &self.pipelines.bind_group_layout
    }

    /// Bind-group layout the dash render stage uses, once dash pipelines exist.
    ///
    /// Coverage with dash artists must create its dash stage against this
    /// layout. `None` means no dash request has been prepared on this renderer.
    #[cfg(feature = "experimental-composite")]
    pub(crate) fn dash_render_layout(&self) -> Option<&wgpu::BindGroupLayout> {
        self.dash_pipelines
            .as_ref()
            .map(|pipelines| &pipelines.layouts.render)
    }

    /// Build the coverage-space stroke stages for one frame.
    ///
    /// This does not create pipelines; D owns their creation and passes them
    /// in. The returned stages borrow no resident point/run/command data and
    /// can be reused for every slot of the frame.
    #[cfg(feature = "experimental-composite")]
    pub(crate) fn coverage_stages(
        &self,
        coverage: &super::super::coverage::CoveragePipelines,
    ) -> Result<CoverageStages, LineError> {
        let line = LinePipelines {
            bind_group_layout: self.pipelines.bind_group_layout.clone(),
            segment: coverage.segment.clone(),
            join: coverage.join.clone(),
            disc_cap: coverage.disc_cap.clone(),
            disc_join: coverage.disc_join.clone(),
        };
        let dash = match (&coverage.dash, &self.dash_pipelines) {
            (Some(render), Some(base)) => Some(DashPipelines {
                layouts: base.layouts.clone(),
                scan: base.scan.clone(),
                tessellate: base.tessellate.clone(),
                finalize: base.finalize.clone(),
                render: render.clone(),
            }),
            _ => None,
        };
        Ok(CoverageStages { line, dash })
    }

    /// Encode exactly one prepared slot with coverage-space stroke stages.
    ///
    /// This reuses the plan's resident points, runs, dash results and curve
    /// results; it re-runs no prepare and no compute. The plan's resolved clip
    /// action is applied first, so the coverage pass uses the same
    /// [`crate::draw::clip::ClipOutcome`] as the composite pass. A slot with an
    /// `Empty` clip returns [`SlotEncodeOutcome::SkippedEmptyClip`] without
    /// touching the pass. The caller owns the coverage pass, its clear, its
    /// resolve and the later composite pass.
    ///
    /// The plan must belong to this renderer and current generation/target.
    #[cfg(feature = "experimental-composite")]
    pub(crate) fn encode_slot_covered(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        draw_index: usize,
        stages: &CoverageStages,
    ) -> Result<SlotEncode, LineError> {
        self.encode_slot_covered_at(pass, plan, draw_index, stages, 0)
    }

    /// Encode one prepared slot into tile `tile_y` of a shared coverage atlas.
    ///
    /// The plan's uniform viewport stays the scene size, so the vertex stages
    /// compute the same clip-space geometry as the scene pass. The pass
    /// viewport is translated to `(0, tile_y)` with the same width and height;
    /// wgpu maps the unchanged NDC rect into that framebuffer rect, which is an
    /// exact integer translation. `encode_slot_with_stages` applies the same
    /// origin to the slot's scissor, so geometry and clip stay aligned.
    ///
    /// The caller must have begun a pass whose attachment is at least
    /// `tile_y + target.height` pixels tall.
    #[cfg(feature = "experimental-composite")]
    pub(crate) fn encode_slot_covered_at(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        draw_index: usize,
        stages: &CoverageStages,
        tile_y: u32,
    ) -> Result<SlotEncode, LineError> {
        self.validate_plan(plan)?;
        let target = plan.target();
        pass.set_viewport(
            0.0,
            tile_y as f32,
            target.width as f32,
            target.height as f32,
            0.0,
            1.0,
        );
        self.encode_slot_with_stages(pass, plan, draw_index, &Stages::Coverage(stages), tile_y)
    }

    /// Drop resident resources for one line. Returns whether an entry existed.
    pub fn remove_line(&mut self, id: LineId) -> bool {
        let removed = self.lines.remove(&id).is_some();
        if removed {
            self.frame_id = self.frame_id.wrapping_add(1);
            self.submission.clear_computed();
        }
        removed
    }

    /// Drop resident resources for one path. Returns whether an entry existed.
    pub fn remove_path(&mut self, id: PathId) -> bool {
        let removed = self.paths.remove(&id).is_some();
        if removed {
            self.frame_id = self.frame_id.wrapping_add(1);
            self.submission.clear_computed();
        }
        removed
    }

    /// Drop all resident line and path resources.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.paths.clear();
        self.frame_id = self.frame_id.wrapping_add(1);
        self.submission.reset();
    }

    /// Number of lines with resident CPU/GPU state.
    pub fn resident_line_count(&self) -> usize {
        self.lines.len()
    }

    /// Number of curve paths with resident CPU/GPU state.
    pub fn resident_path_count(&self) -> usize {
        self.paths.len()
    }

    /// Test-only snapshot of the open upload transaction and staging pool.
    #[cfg(test)]
    pub(crate) fn upload_state(&self) -> crate::render::upload::UploadState {
        self.uploads.borrow().state()
    }
}

pub(super) fn check_frame_id(prepared: u64, current: u64) -> Result<(), LineError> {
    if prepared == current {
        Ok(())
    } else {
        Err(LineError::StaleFramePlan { prepared, current })
    }
}
