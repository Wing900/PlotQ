//! Immutable prepared stroke-frame plan and its ordered artist payloads.

use std::sync::Arc;

use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorAction};
use crate::draw::frame::{FrameError, FramePlan};
use crate::model::{LineId, PathId};

#[cfg(feature = "experimental-depth")]
use crate::render::primitives::stroke::LineAppearance;
use crate::render::primitives::stroke::curve::CurveUpdate;
use crate::render::primitives::stroke::instanced::LineInstancing;
#[cfg(feature = "experimental-depth")]
use crate::render::primitives::stroke::instanced::{InstanceDescriptor, InstancedLine};
use crate::render::primitives::stroke::pipeline::LineTargetInfo;
use crate::render::primitives::stroke::resources::LineUpdate;
#[cfg(feature = "experimental-depth")]
use crate::render::primitives::stroke::resources::UniformSpan;
use crate::render::primitives::stroke::{LineCap, LineError, LineJoin};

use super::identity::{FrameAlphaMode, LineRendererInstance};
#[cfg(feature = "experimental-depth")]
use super::stats::PrepareProbe;
use super::stats::{LineDrawStats, LineSlotKind};

/// One arena line's uniform range, resolved against the plan's buffer.
#[cfg(feature = "experimental-depth")]
#[derive(Debug, Clone, Copy)]
pub(crate) struct UniformRange<'a> {
    /// Buffer the range belongs to.
    pub(crate) target: &'a wgpu::Buffer,
    /// The range itself.
    pub(crate) span: &'a UniformSpan,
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
    /// Validated source alpha, captured per slot during preparation.
    opaque_slots: Vec<bool>,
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

mod contract;
mod update;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
