//! Resident line/path ownership and frame command orchestration.
#[cfg(feature = "experimental-depth")]
pub(crate) mod batch;
mod compute;
mod diagnostics;
mod identities;
#[cfg(feature = "experimental-depth")]
mod instancing;
#[cfg(feature = "experimental-join-filter")]
mod join_filter;
mod layout;
mod prepare;
mod store;
use super::curve::{CurvePending, CurvePipelines, CurveResources};
use super::dash::DashPending;
use super::dash::pipeline::DashPipelines;
use super::draw_ranges::round_pass_ranges;
use super::frame::{
    DrawTarget, FrameAlphaMode, LineEncodeStats, LineFramePlan, LineRendererInstance, PlannedCurve,
    PlannedLine, check_plan_binding,
};
use super::indexed::Part;
#[cfg(feature = "experimental-depth")]
use super::instanced::InstancedState;
use super::instanced::LineInstancing;
use super::pipeline::LinePipelines;
use super::resources::{LegacyLineWrite, LineBinding};
use super::{
    LineCap, LineCapabilities, LineError, LineJoin, LineTargetInfo, SlotEncode, SlotEncodeOutcome,
    pipeline,
};
use crate::draw::clip::ScissorAction;
use crate::model::{LineId, PathId};
use crate::render::core::memory::arena::LineArena;
use crate::render::core::memory::upload::{FrameUploads, UploadRecovery, UploadTraceEntry};
use compute::ComputeSubmission;
use layout::BatchLayout;
use prepare::IdScratch;
use std::cell::RefCell;
use std::collections::HashMap;
use store::{DenseLineStore, LineSlotRef};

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
    #[cfg(feature = "experimental-join-filter")]
    join_filter: Option<join_filter::JoinFilter>,
    indices: Option<wgpu::Buffer>,
    pipelines: LinePipelines,
    dash_pipelines: Option<DashPipelines>,
    curve_pipelines: Option<CurvePipelines>,
    format: wgpu::TextureFormat,
    sample_count: u32,
    target: Option<LineTargetInfo>,
    frame_id: u64,
    instance: LineRendererInstance,
    submission: ComputeSubmission,
    lines: DenseLineStore,
    paths: HashMap<PathId, CurveResources>,
    uploads: RefCell<FrameUploads>,
    arena: Option<LineArena>,
    instancing: LineInstancing,
    /// Drop per-artist uniform writes that an instanced batch replaces.
    ///
    /// Off by default, so the historical one-write-per-line path stays exact.
    skip_legacy_uniforms: bool,
    /// Whether the fused batch loop owns the short-line support range.
    ///
    /// On by default. The experiment turns it off to measure the per-line
    /// path with the same arena and instancing switches, so the two arms
    /// differ only in the loop that prepares the lines.
    fuse_batch: bool,
    #[cfg(feature = "experimental-depth")]
    instanced: Option<InstancedState>,
    /// Per-frame vectors reused across prepares.
    ///
    /// A dense frame prepares every line every frame, so the per-line
    /// bookkeeping vectors are the same length each time. Keeping them on the
    /// renderer turns a per-frame allocation into a per-frame fill.
    frame_scratch: FrameScratch,
    /// Reused id buffers for the per-frame duplicate check.
    id_scratch: IdScratch,
    /// Cached logical layout of the last prepared frame.
    ///
    /// A dense frame replaces every endpoint but keeps its slots, target and
    /// alpha mode, so the validated plan, painter order and slot maps are the
    /// same every frame. This holds them until a structural input changes.
    layout: Option<BatchLayout>,
    identities: identities::RequestIdentities,
}

/// Vectors one prepare fills and the next prepare clears.
#[derive(Default)]
pub(crate) struct FrameScratch {
    /// Per request: the slot reference the geometry pass resolved.
    pub(crate) resolved: Vec<Option<LineSlotRef>>,
    /// Per request: the deferred per-artist write, when the line has geometry.
    pub(crate) pending: Vec<Option<(u32, Option<LegacyLineWrite>)>>,
    /// Buffers the fused batch loop reuses between frames.
    #[cfg(feature = "experimental-depth")]
    pub(crate) batch: batch::BatchScratch,
}

/// Stroke stages selected for one encode call.
enum Stages<'a> {
    Color {
        line: &'a LinePipelines,
        dash: Option<&'a DashPipelines>,
    },
}

impl Stages<'_> {
    fn line(&self) -> &LinePipelines {
        match self {
            Self::Color { line, .. } => line,
        }
    }

    fn dash(&self) -> Option<&DashPipelines> {
        match self {
            Self::Color { dash, .. } => *dash,
        }
    }
}

impl LineRenderer {
    /// Borrow the existing open frame transport for a sibling primitive.
    #[cfg(any(
        feature = "gpu-fill",
        feature = "gpu-image",
        feature = "gpu-marker",
        all(feature = "experimental-depth", feature = "text")
    ))]
    pub(crate) fn shared_uploads(
        &self,
        plan: &LineFramePlan,
    ) -> Result<std::cell::RefMut<'_, FrameUploads>, LineError> {
        self.validate_plan(plan)?;
        Ok(self.uploads.borrow_mut())
    }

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
        let pipelines = pipeline::create_pipelines(device, format, sample_count)?;
        Ok(Self::from_pipelines(pipelines, format, sample_count))
    }

    /// Share immutable handles only. Frame identity, uploads and stores stay local.
    pub(crate) fn from_pipelines(
        pipelines: LinePipelines,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Self {
        Self {
            pipelines,
            #[cfg(feature = "experimental-join-filter")]
            join_filter: None,
            indices: None,
            dash_pipelines: None,
            curve_pipelines: None,
            format,
            sample_count,
            target: None,
            frame_id: 0,
            instance: LineRendererInstance::allocate(),
            submission: ComputeSubmission::default(),
            lines: DenseLineStore::default(),
            paths: HashMap::new(),
            uploads: RefCell::new(FrameUploads::new()),
            arena: None,
            instancing: LineInstancing::Off,
            skip_legacy_uniforms: false,
            fuse_batch: true,
            #[cfg(feature = "experimental-depth")]
            instanced: None,
            frame_scratch: FrameScratch::default(),
            id_scratch: IdScratch::default(),
            layout: None,
            identities: identities::RequestIdentities::default(),
        }
    }

    /// Route solid lines through one shared storage arena.
    ///
    /// Dash and curve lines keep their own buffers; the arena covers the solid
    /// stroke path only. [`crate::render::OffscreenRenderer::new`] and
    /// [`crate::render::SurfaceRenderer::new`] apply this from the
    /// [`crate::render::StorageStrategy`] in their config.
    pub fn enable_arena(&mut self, device: &wgpu::Device) {
        if self.arena.is_none() {
            self.arena = Some(LineArena::new(device, &self.pipelines.bind_group_layout));
        }
    }

    /// Whether this renderer routes solid lines through the shared arena.
    pub const fn uses_arena(&self) -> bool {
        self.arena.is_some()
    }

    /// Select the instanced short-line fast path.
    ///
    /// The default is [`LineInstancing::Off`], so an existing caller keeps the
    /// per-artist encoder. The switch is snapshotted into each plan, so toggling
    /// it mid-frame cannot reinterpret an existing plan.
    pub fn set_instancing(&mut self, instancing: LineInstancing) {
        self.instancing = instancing;
    }

    /// Instancing switch this renderer prepares frames with.
    pub fn instancing(&self) -> LineInstancing {
        self.instancing
    }

    /// Select merged point uploads for the shared arena.
    ///
    /// The default is off, so the historical one-copy-per-line behaviour stays
    /// the control arm. When on, the arena keeps a CPU mirror of the point
    /// buffer and merges a frame's point writes into the fewest spans whose
    /// every byte is owned. Requires the arena; a renderer without one ignores
    /// the switch.
    pub fn set_merge_points(&mut self, merge: bool) {
        if let Some(arena) = self.arena.as_mut()
            && arena.merge_points() != merge
        {
            arena.set_merge_points(merge);
            self.lines
                .for_each_mut(|resources| resources.invalidate_point_residency());
        }
    }

    /// Whether merged point uploads are enabled.
    pub fn merge_points(&self) -> bool {
        self.arena.as_ref().is_some_and(LineArena::merge_points)
    }

    /// Select whether per-artist uniform writes an instanced batch replaces
    /// are dropped before the frame is flushed.
    ///
    /// Off by default, which keeps the historical behaviour: every prepared
    /// line records its uniform write whether or not the depth route draws it
    /// through a batch. On drops exactly those writes, which is the U1
    /// mechanism. This is renderer state, so it applies to every later frame.
    pub fn set_skip_legacy_uniforms(&mut self, skip: bool) {
        self.skip_legacy_uniforms = skip;
    }

    /// Whether per-artist uniform writes are dropped for instanced slots.
    pub fn skip_legacy_uniforms(&self) -> bool {
        self.skip_legacy_uniforms
    }
    /// Whether the fused batch loop owns the short-line support range.
    pub fn set_fuse_batch(&mut self, fuse: bool) {
        self.fuse_batch = fuse;
    }

    /// Whether the fused batch loop owns the short-line support range.
    pub fn fuse_batch(&self) -> bool {
        self.fuse_batch
    }

    /// Index lookups the resident-line store has answered.
    ///
    /// Measurement only. Every entry point that reads the id index counts, so
    /// a caller can report how many hash lookups one prepare performed instead
    /// of inferring the number from the source. The count is cumulative over
    /// the renderer's lifetime; a caller subtracts two readings.
    #[allow(dead_code)]
    pub fn line_lookups(&self) -> u64 {
        self.lines.lookups()
    }

    /// Arena counters for one experiment sample.
    pub fn arena_stats(&self) -> Option<crate::render::core::memory::arena::ArenaStats> {
        self.arena.as_ref().map(LineArena::stats)
    }

    /// `copy_buffer_to_buffer` commands the current frame's upload flush
    /// encoded.
    ///
    /// The count is only final after `encode_compute_tracked` flushed the
    /// transaction, so callers read it after encoding, never after prepare.
    pub(crate) fn upload_copy_count(&self) -> u64 {
        self.uploads.borrow().copy_count()
    }

    /// Register the arena completion callback for the submission that just
    /// carried `plan`.
    ///
    /// Call this after `Queue::submit` returned for that plan. The callback
    /// proves that the plan's frame and every earlier frame completed, which
    /// lets the arena reuse ranges retired by those frames.
    ///
    /// # Errors
    ///
    /// A foreign renderer's plan is rejected before any completion callback.
    pub fn after_submit(&self, queue: &wgpu::Queue, plan: &LineFramePlan) -> Result<(), LineError> {
        super::frame::check_plan_owner(plan.renderer_instance(), self.instance)?;
        self.after_submit_validated(queue, plan);
        Ok(())
    }

    fn after_submit_validated(&self, queue: &wgpu::Queue, plan: &LineFramePlan) {
        if let Some(arena) = self.arena.as_ref() {
            arena.after_submit(queue, plan.frame_id());
        }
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

    /// Encode one ordered slot without clearing, submitting, or drawing siblings.
    ///
    /// Index refers to this plan's sorted slot sequence. Every invocation
    /// revalidates plan owner/generation/target and preserves the same clip and
    /// alpha rules per slot. An opaque slot in a mixed-alpha, non-instanced
    /// plan can use the ordinary color route. Transparent slots still require
    /// coverage or depth. Figure coordinators use it to interleave primitives.
    pub fn encode_slot_tracked(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        draw_index: usize,
    ) -> Result<LineEncodeStats, LineError> {
        self.validate_plan(plan)?;
        if plan.alpha_mode() == FrameAlphaMode::Experimental && !plan.opaque_at(draw_index) {
            return Err(LineError::ExperimentalFrameRequiresCoverage);
        }
        let stages = Stages::Color {
            line: &self.pipelines,
            dash: self.dash_pipelines.as_ref(),
        };
        let mut stats = LineEncodeStats {
            slots_total: 1,
            ..LineEncodeStats::default()
        };
        stats.record(self.encode_slot_with_stages(pass, plan, draw_index, &stages)?);
        Ok(stats)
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
            let slot = self.encode_slot_with_stages(pass, plan, draw_index, stages)?;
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
        let (x, y, width, height) = rect.as_wgpu_tuple();
        pass.set_scissor_rect(x, y, width, height);
        result.scissor_set = true;
        match prepared {
            Some(DrawTarget::Line(index)) => {
                let item = plan
                    .items()
                    .get(index)
                    .ok_or(LineError::InvalidConfiguration { name: "line item" })?;
                let (line_draws, dash_draws) = self.encode_line(pass, item, stages, &item.runs)?;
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

    #[cfg(feature = "text")]
    pub(crate) fn encode_opaque_span(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        span: std::ops::Range<u32>,
    ) -> Result<u64, LineError> {
        let item = plan
            .items()
            .first()
            .ok_or(LineError::InvalidConfiguration {
                name: "missing retained line",
            })?;
        let stages = Stages::Color {
            line: &self.pipelines,
            dash: None,
        };
        Ok(self
            .encode_line(pass, item, &stages, std::slice::from_ref(&span))?
            .0)
    }

    fn encode_line(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        item: &PlannedLine,
        stages: &Stages<'_>,
        runs: &[std::ops::Range<u32>],
    ) -> Result<(u64, u64), LineError> {
        #[cfg(feature = "experimental-depth")]
        if item.batch.is_some() {
            return Err(LineError::InvalidConfiguration {
                name: "batch-only item requires ordered depth",
            });
        }
        let resources = self
            .lines
            .get_by_id(item.id)
            .ok_or(LineError::InvalidConfiguration {
                name: "line resource",
            })?;
        let binding = resources.binding().ok_or(LineError::InvalidConfiguration {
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
        match binding {
            LineBinding::Independent(bind_group) => pass.set_bind_group(0, bind_group, &[0]),
            LineBinding::Arena { uniform_offset } => {
                let arena = self
                    .arena
                    .as_ref()
                    .ok_or(LineError::InvalidConfiguration { name: "line arena" })?;
                pass.set_bind_group(0, arena.bind_group(), &[uniform_offset]);
            }
        }
        draws += Part::Segment.draw(
            pass,
            runs,
            &line.segment,
            &line.triangles[0],
            self.indices.as_ref(),
        )?;
        if item.join != LineJoin::Round {
            draws += Part::Join.draw(
                pass,
                runs,
                &line.join,
                &line.triangles[1],
                self.indices.as_ref(),
            )?;
        }
        if item.cap == LineCap::Round || item.join == LineJoin::Round {
            let ranges = round_pass_ranges(runs, item.cap, item.join, item.arc_segments)?;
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

    /// Build depth pipelines against this renderer's stroke bind-group layout.
    ///
    /// `color_format` is the depth route's `Rgba8Unorm` target, which differs
    /// from the renderer's own sRGB target. The bind-group layout, resident
    /// buffers and curve resources are shared with the opaque pipelines.
    ///
    /// When this renderer already owns dash pipelines, the depth route also
    /// receives a depth variant of the dash render stage. The dash compute
    /// stages are format-independent and are shared.
    ///
    /// A renderer that has not prepared a dash request yet owns no dash
    /// pipelines, so the depth route starts without a dash stage. The depth
    /// entry calls [] after prepare, once the
    /// first dash request has installed them.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn create_depth_stages(
        &self,
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        compare: wgpu::CompareFunction,
        depth_write: bool,
    ) -> Result<super::DepthStages, LineError> {
        super::depth::create_depth_stages(
            device,
            color_format,
            depth_format,
            self.sample_count,
            &self.pipelines.bind_group_layout,
            self.dash_pipelines.as_ref(),
            super::DepthPipelineConfig {
                compare,
                depth_write,
            },
        )
    }

    /// Install the depth dash stage once prepare has created the dash pipelines.
    ///
    /// Returns  when the stage was created. A renderer with no dash
    /// pipelines yet returns , and the caller retries on the next frame
    /// that contains a dash artist.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn ensure_depth_dash_stage(
        &self,
        device: &wgpu::Device,
        stages: &mut super::DepthStages,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        compare: wgpu::CompareFunction,
        depth_write: bool,
    ) -> Result<bool, LineError> {
        if stages.dash.is_some() {
            return Ok(true);
        }
        let Some(base) = self.dash_pipelines.as_ref() else {
            return Ok(false);
        };
        let dash_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PlotQ dash depth render layout"),
            bind_group_layouts: &[Some(&base.layouts.render)],
            immediate_size: 0,
        });
        let render = super::dash::pipeline::create_depth_render_pipeline(
            device,
            &dash_layout,
            color_format,
            depth_format,
            self.sample_count,
            compare,
            depth_write,
        )?;
        stages.dash = Some(base.with_depth_render(render));
        Ok(true)
    }

    /// Encode one prepared slot with the depth pipelines and one constant
    /// per-artist depth.
    ///
    /// The vertex stages keep `z = 0` and `w = 1`; the constant depth comes
    /// from the render-pass viewport depth range. The caller owns the depth
    /// attachment, its clear and the pass.
    ///
    /// A dash slot draws through the depth variant of the dash render stage.
    /// Every dash fragment of one artist shares the slot's constant depth, so
    /// the `Less` compare lets the first fragment of a sample win and later
    /// overlapping fragments of the same artist blend at most once.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn encode_slot_depth(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        draw_index: usize,
        stages: &super::DepthStages,
        depth: f32,
    ) -> Result<SlotEncode, LineError> {
        if !depth.is_finite() || !(0.0..=1.0).contains(&depth) {
            return Err(LineError::InvalidConfiguration { name: "depth" });
        }
        self.validate_plan(plan)?;
        let target = plan.target();
        pass.set_viewport(
            0.0,
            0.0,
            target.width as f32,
            target.height as f32,
            depth,
            depth,
        );
        let stages = Stages::Color {
            line: &stages.line,
            dash: stages.dash.as_ref(),
        };
        self.encode_slot_with_stages(pass, plan, draw_index, &stages)
    }

    /// Start recording this frame's upload writes with their sources.
    ///
    /// The recorder copies each write's bytes, so a traced frame is timed
    /// separately from the frames that produce the p50/p95 figure. Nothing is
    /// read back from the GPU.
    pub fn begin_upload_trace(&mut self) {
        self.uploads.borrow_mut().begin_trace();
        if let Some(arena) = self.arena.as_mut() {
            arena.record_uniform_writes(true);
        }
    }

    /// Stop recording and return the writes of the frame just traced.
    pub fn take_upload_trace(&mut self) -> Option<Vec<UploadTraceEntry>> {
        if let Some(arena) = self.arena.as_mut() {
            arena.record_uniform_writes(false);
        }
        self.uploads.borrow_mut().take_trace()
    }

    /// Take the upload recovery work parked for the backend frame
    /// coordinator.
    ///
    /// `None` means no transaction left bytes behind. LineRenderer only
    /// forwards this: whether a recovery is completed through the named
    /// recovery submit or a native-write fallback stays a backend decision.
    pub(crate) fn take_upload_recovery(&mut self) -> Option<UploadRecovery> {
        self.uploads.borrow_mut().take_recovery()
    }

    /// Stage one parked upload recovery into the recovery submit's encoder.
    ///
    /// Returns `false` when the work carries no usable staging slot, so the
    /// recovery submit falls back to [`UploadRecovery::write_direct`].
    pub(crate) fn stage_upload_recovery(
        &mut self,
        work: &UploadRecovery,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        self.uploads.borrow_mut().stage_recovery(work, encoder)
    }

    /// Bytes this frame wrote into one arena uniform slot.
    ///
    /// `None` means this frame wrote nothing into the slot, so its bytes belong
    /// to an earlier frame. A bulk copy that wants to merge two uniform writes
    /// reads the gap slots through this accessor and leaves a `None` gap alone.
    pub fn arena_uniform_write(&self, slot: u32) -> Option<&[u8]> {
        self.arena.as_ref()?.uniform_write(slot)
    }

    /// Drop resident resources for one line. Returns whether an entry existed.
    ///
    /// An arena-backed line returns its range to the arena, retired at the
    /// current frame id so an in-flight frame cannot see it overwritten.
    pub fn remove_line(&mut self, id: LineId) -> bool {
        let removed = self.lines.remove(id);
        if let Some(mut resources) = removed {
            if let Some(arena) = self.arena.as_mut() {
                resources.release_arena(arena, self.frame_id);
            }
            self.frame_id = self.frame_id.wrapping_add(1);
            self.submission.clear_computed();
            self.layout = None;
            return true;
        }
        false
    }

    /// Drop resident resources for one path. Returns whether an entry existed.
    pub fn remove_path(&mut self, id: PathId) -> bool {
        let removed = self.paths.remove(&id).is_some();
        if removed {
            self.frame_id = self.frame_id.wrapping_add(1);
            self.submission.clear_computed();
            self.layout = None;
        }
        removed
    }

    /// Drop all resident line and path resources.
    ///
    /// An arena-backed line returns its range before the entry is dropped;
    /// without that the arena's live count would leak and the range would
    /// never be recycled.
    pub fn clear(&mut self) {
        #[cfg(feature = "experimental-join-filter")]
        {
            self.join_filter = None;
        }
        let frame_id = self.frame_id;
        let mut arena = self.arena.as_mut();
        self.lines.clear_with(|mut resources| {
            if let Some(arena) = arena.as_deref_mut() {
                resources.release_arena(arena, frame_id);
            }
        });
        self.paths.clear();
        self.frame_id = self.frame_id.wrapping_add(1);
        self.submission.reset();
        self.layout = None;
    }

    /// Drop every line and path and start the arena from empty buffers.
    pub fn clear_with_arena_reset(&mut self, device: &wgpu::Device) {
        #[cfg(feature = "experimental-join-filter")]
        {
            self.join_filter = None;
        }
        self.lines.clear_with(|_| {});
        self.paths.clear();
        self.layout = None;
        if let Some(arena) = self.arena.as_mut() {
            arena.reset(device);
        }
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
    pub(crate) fn upload_state(&self) -> crate::render::core::memory::upload::UploadState {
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
