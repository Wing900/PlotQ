//! Opt-in transparent frame execution (C04, experimental).
//!
//! One frame is executed as this ordered sequence:
//!
//! ```text
//! validate frame order, plan entries and geometry sources
//! allocate one coverage target per drawable artist
//! for each drawable artist in that order:
//!     clear its coverage target, rasterize the existing stroke geometry, resolve
//! clear the single-sample encoded scene once, then composite every artist
//! present the encoded scene to an sRGB surface, or export it explicitly
//! ```
//!
//! Each artist's alpha is resolved once by
//! [`super::ArtistLayer::resolved_source_alpha`] and applied once by the
//! composite shader; each coverage target holds the per-sample union of that
//! artist's body, join, cap, dash or curve primitives. The scene target is
//! single-sample and is cleared once even when the frame is empty or every
//! artist is transparent. When the coverage byte budget cannot hold one target
//! per artist, the executor falls back to one reusable target and one composite
//! pass per artist. An opaque frame keeps the existing single-pass fast path;
//! this executor is reached only through the explicit experimental
//! `draw_frame_composite` entries. The resident geometry adapter
//! (`crate::render::line::LineCoverageSource`) re-issues each slot's existing
//! draws, including solid, Round, Dash and Curve.
//!
//! # Ownership
//!
//! [`TransparentFrameExecutor`] owns the scene texture, the coverage target set,
//! the composite uniform ring and bind groups, the coverage pipelines and the
//! optional presentation adapter. The caller owns the device, queue, command
//! encoder, submission, window surface and readback path. Nothing here presents,
//! reads pixels back or waits for the GPU.
//!
//! # Submission, export and presentation
//!
//! The executor never submits. The caller marks a scene with
//! `TransparentFrameExecutor::mark_submitted` only after `Queue::submit`; the
//! explicit export entry rejects a scene that was replaced or never submitted.
//! Window presentation asks `TransparentFrameExecutor::present_ready` instead
//! of assuming that an existing executor has a configured adapter, so a failed
//! `configure_present` is retried by the next frame.
//!
//! # Not a measurement
//!
//! [`FrameReport`] counters are encoded-work counts. Byte figures are
//! arithmetic from the target size and the clip scissor, not a VRAM or
//! bandwidth measurement, and no speed-up is claimed.

mod encode;
mod executor;
mod scene;
mod schedule;
mod wiring;

pub use executor::TransparentFrameExecutor;
pub use schedule::{CoverageGeometry, FrameSchedule, ScheduledLayer, SlotGeometry};

pub(crate) use wiring::{
    ExecutorTarget, build_plan, coverage_sources, ensure_executor, schedule_geometry,
};

use crate::draw::clip::ClipError;
use crate::render::coverage::CoverageError;

use super::CompositeError;
use super::layer::{Background, GeometryKind, SkipReason};
use super::present::PresentError;
use super::stats::CompositeStats;

/// Static configuration of one [`TransparentFrameExecutor`].
#[derive(Debug, Clone, Copy)]
pub struct ExecutorConfig {
    /// Physical target width in pixels.
    pub width: u32,
    /// Physical target height in pixels.
    pub height: u32,
    /// Coverage samples per pixel: 1 or 4. The scene stays single-sample.
    pub sample_count: u32,
    /// Scene background. Alpha below 255 selects the premultiplied storage
    /// contract and disables window presentation.
    pub background: Background,
    /// Logical byte budget for the coverage scratch pair.
    pub coverage_budget_bytes: u64,
}

/// Identity of the target a resize compares against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetGeometry {
    /// Physical width in pixels.
    pub width: u32,
    /// Physical height in pixels.
    pub height: u32,
    /// Coverage sample count.
    pub sample_count: u32,
}

/// Resource action a size or sample-count change requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeAction {
    /// The target geometry is unchanged; no resource is touched.
    Unchanged,
    /// The scene texture is replaced; coverage textures recreate lazily on the
    /// next frame because their cache key changed.
    RecreateScene,
    /// The scene texture and the coverage pipelines are replaced. Used when the
    /// sample count changes.
    RecreateSceneAndCoveragePipelines,
}

/// Decide what a resize must recreate.
///
/// A size change alters the scene texture and the coverage cache key; a sample
/// count change additionally alters every coverage pipeline. The old resources
/// stay resident until the new ones exist.
pub const fn resize_action(old: TargetGeometry, new: TargetGeometry) -> ResizeAction {
    if old.sample_count != new.sample_count {
        ResizeAction::RecreateSceneAndCoveragePipelines
    } else if old.width != new.width || old.height != new.height {
        ResizeAction::RecreateScene
    } else {
        ResizeAction::Unchanged
    }
}

/// Ring capacity for a frame with `layers` drawn artists.
///
/// Zero layers need no ring. A positive count rounds up to a power of two so a
/// steady artist count does not rebuild every frame. The maximum is
/// [`super::MAX_COMPOSITE_LAYERS`]; larger frames are a typed error, never a
/// wrap or a clamp.
pub fn ring_capacity_for(layers: u32) -> Result<u32, FrameError> {
    if layers == 0 {
        return Ok(0);
    }
    if layers > super::MAX_COMPOSITE_LAYERS {
        return Err(FrameError::UniformCapacityExceeded {
            required: layers,
            capacity: super::MAX_COMPOSITE_LAYERS,
        });
    }
    Ok(layers.next_power_of_two())
}

/// Transparent frame planning, resource and presentation errors.
#[derive(Debug)]
pub enum FrameError {
    /// Clip target validation failed.
    Target(ClipError),
    /// Coverage target allocation or pipeline creation failed.
    Coverage(CoverageError),
    /// Composite pipeline, uniform ring or draw failed.
    Composite(CompositeError),
    /// Presentation contract or pipeline failed.
    Present(PresentError),
    /// Scene texture creation failed; the previous scene remains resident.
    SceneAllocation(String),
    /// The executor was released and a scene is still required.
    Released,
    /// The frame order and the composite plan hold different entry counts.
    OrderLengthMismatch {
        /// Draw positions in the frame order.
        order: usize,
        /// Entries in the composite plan.
        plan: usize,
    },
    /// A composite plan entry does not occupy the frame order position it was
    /// built for.
    OrderMismatch {
        /// Draw position.
        index: usize,
        /// Slot id in the frame order.
        order_slot: u32,
        /// Slot id in the composite plan entry.
        plan_slot: u32,
    },
    /// The geometry source list and the composite plan hold different lengths.
    GeometryLengthMismatch {
        /// Sources supplied.
        geometry: usize,
        /// Entries in the composite plan.
        plan: usize,
    },
    /// A drawable entry has no geometry encoder.
    MissingGeometry {
        /// Artist frame slot.
        slot: u32,
    },
    /// A drawable entry resolved to `Paint::None`.
    MissingColor {
        /// Artist frame slot.
        slot: u32,
    },
    /// A skipped entry supplied geometry; the executor would ignore it.
    UnexpectedGeometry {
        /// Artist frame slot.
        slot: u32,
        /// Why the entry is skipped.
        reason: SkipReason,
    },
    /// A geometry source is paired with a different slot.
    GeometrySlotMismatch {
        /// Draw position.
        index: usize,
        /// Slot id the plan entry requires.
        expected: u32,
        /// Slot id the source declares.
        actual: u32,
    },
    /// A geometry source declares a different primitive kind.
    GeometryKindMismatch {
        /// Artist frame slot.
        slot: u32,
        /// Kind the composite plan requires.
        expected: GeometryKind,
        /// Kind the source declares.
        actual: GeometryKind,
    },
    /// A dash layer was scheduled but the executor has no dash coverage
    /// pipeline.
    DashCoverageUnavailable {
        /// Artist frame slot.
        slot: u32,
    },
    /// A drawable layer produced no coverage pass, which contradicts the clip
    /// check performed by the schedule.
    CoveragePassSkipped {
        /// Artist frame slot.
        slot: u32,
    },
    /// Coverage textures are not resident after a successful `ensure`.
    CoverageTargetsMissing,
    /// The drawn layer count exceeds the uniform ring or the hard limit.
    UniformCapacityExceeded {
        /// Layers that need a slot.
        required: u32,
        /// Ring capacity or hard limit.
        capacity: u32,
    },
    /// Presentation was requested before `configure_present`.
    PresentNotConfigured,
    /// The line route rejected the frame-local coverage stage build.
    Line(crate::render::line::LineError),
    /// A frame-order position has no slot or clip entry.
    MissingOrderEntry {
        /// Position in `ordered_slots`.
        index: usize,
    },
    /// A slot has no [`super::super::LayerPaint`] entry.
    MissingLayer {
        /// Artist frame slot.
        slot: u32,
    },
    /// A layer paint names a slot outside the prepared frame.
    UnknownLayerSlot {
        /// Slot the caller supplied.
        slot: u32,
    },
    /// Test-only abort point: the frame was dropped after its compute encode
    /// and before submission. Never produced by a release build.
    #[cfg(test)]
    InjectedAfterCompute,
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Target(error) => write!(f, "clip target: {error}"),
            Self::Coverage(error) => write!(f, "coverage: {error}"),
            Self::Composite(error) => write!(f, "composite: {error}"),
            Self::Present(error) => write!(f, "present: {error}"),
            Self::SceneAllocation(message) => write!(f, "scene allocation failed: {message}"),
            Self::Released => write!(f, "transparent frame executor has been released"),
            Self::OrderLengthMismatch { order, plan } => write!(
                f,
                "frame order has {order} slots but the composite plan has {plan} entries"
            ),
            Self::OrderMismatch {
                index,
                order_slot,
                plan_slot,
            } => write!(
                f,
                "frame order position {index} is slot {order_slot}, composite entry is slot {plan_slot}"
            ),
            Self::GeometryLengthMismatch { geometry, plan } => write!(
                f,
                "geometry source list has {geometry} entries but the composite plan has {plan}"
            ),
            Self::MissingGeometry { slot } => {
                write!(f, "drawable slot {slot} has no geometry encoder")
            }
            Self::MissingColor { slot } => {
                write!(f, "drawable slot {slot} has no paint colour")
            }
            Self::UnexpectedGeometry { slot, reason } => write!(
                f,
                "slot {slot} supplies geometry but is skipped ({reason:?})"
            ),
            Self::GeometrySlotMismatch {
                index,
                expected,
                actual,
            } => write!(
                f,
                "geometry source {index} declares slot {actual}, expected {expected}"
            ),
            Self::GeometryKindMismatch {
                slot,
                expected,
                actual,
            } => write!(
                f,
                "slot {slot} declares geometry {actual:?}, composite entry requires {expected:?}"
            ),
            Self::DashCoverageUnavailable { slot } => write!(
                f,
                "slot {slot} is a dash layer but no dash coverage pipeline was created"
            ),
            Self::CoveragePassSkipped { slot } => write!(
                f,
                "slot {slot} was scheduled as drawable but its coverage pass was skipped"
            ),
            Self::CoverageTargetsMissing => write!(f, "coverage textures are not resident"),
            Self::UniformCapacityExceeded { required, capacity } => write!(
                f,
                "composite needs {required} uniform slots, capacity is {capacity}"
            ),
            Self::PresentNotConfigured => write!(f, "presentation adapter is not configured"),
            Self::Line(error) => write!(f, "line coverage stage: {error}"),
            Self::MissingOrderEntry { index } => {
                write!(f, "frame order position {index} has no slot or clip entry")
            }
            Self::MissingLayer { slot } => write!(f, "slot {slot} has no layer paint"),
            Self::UnknownLayerSlot { slot } => {
                write!(f, "layer paint slot {slot} is outside the prepared frame")
            }
            #[cfg(test)]
            Self::InjectedAfterCompute => write!(f, "test-only abort after compute encode"),
        }
    }
}

impl std::error::Error for FrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Target(error) => Some(error),
            Self::Coverage(error) => Some(error),
            Self::Composite(error) => Some(error),
            Self::Present(error) => Some(error),
            Self::Line(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ClipError> for FrameError {
    fn from(error: ClipError) -> Self {
        Self::Target(error)
    }
}

impl From<CoverageError> for FrameError {
    fn from(error: CoverageError) -> Self {
        Self::Coverage(error)
    }
}

impl From<CompositeError> for FrameError {
    fn from(error: CompositeError) -> Self {
        Self::Composite(error)
    }
}

impl From<PresentError> for FrameError {
    fn from(error: PresentError) -> Self {
        Self::Present(error)
    }
}

/// Encoded work of one transparent frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameReport {
    /// Coverage and composite counters. `layers_total` includes skipped
    /// artists; `coverage.draws` is the number of draws the geometry encoders
    /// actually returned.
    pub composite: CompositeStats,
    /// Scene clears encoded. Always one, including empty frames.
    pub scene_clears: u32,
    /// Scene render passes: separate clear passes plus composite passes.
    pub scene_passes: u32,
    /// Bytes written by the single scene clear.
    pub scene_clear_bytes: u64,
    /// Distinct uniform slots used by this frame.
    pub uniform_slots_used: u32,
    /// `Queue::write_buffer` calls used for composite uniforms.
    pub uniform_writes: u32,
    /// Resident per-artist coverage targets used by this frame.
    pub coverage_targets: u32,
    /// Whether every composite draw was merged into one render pass.
    pub merged_composite: bool,
    /// Coverage draws the schedule expected from the prepared geometry.
    pub planned_coverage_draws: u64,
    /// Frames whose coverage texture pair was recreated.
    pub coverage_rebuilds: u32,
    /// Composite bind groups rebuilt because the coverage texture or capacity
    /// changed.
    pub binding_rebuilds: u32,
    /// Layers skipped because the resolved source alpha was zero.
    pub skipped_zero_alpha: u32,
    /// Layers skipped because the resolved clip was empty.
    pub skipped_empty_clip: u32,
}

impl FrameReport {
    /// Arithmetic bytes for the recorded frame.
    ///
    /// This is a budget from target sizes and scissors. It is not a bandwidth or
    /// VRAM measurement and must not be quoted as one.
    pub const fn total_bytes_estimated(self) -> u64 {
        self.composite
            .total_bytes()
            .saturating_add(self.scene_clear_bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::{ResizeAction, TargetGeometry, resize_action, ring_capacity_for};

    #[test]
    fn resize_action_recreates_only_what_changed() {
        let base = TargetGeometry {
            width: 640,
            height: 480,
            sample_count: 4,
        };
        assert_eq!(resize_action(base, base), ResizeAction::Unchanged);
        assert_eq!(
            resize_action(base, TargetGeometry { width: 800, ..base }),
            ResizeAction::RecreateScene
        );
        assert_eq!(
            resize_action(
                base,
                TargetGeometry {
                    sample_count: 1,
                    ..base
                }
            ),
            ResizeAction::RecreateSceneAndCoveragePipelines
        );
    }

    #[test]
    fn ring_capacity_rounds_up_and_rejects_oversize_frames() {
        assert_eq!(ring_capacity_for(0).ok(), Some(0));
        assert_eq!(ring_capacity_for(1).ok(), Some(1));
        assert_eq!(ring_capacity_for(3).ok(), Some(4));
        assert_eq!(
            ring_capacity_for(super::super::MAX_COMPOSITE_LAYERS).ok(),
            Some(super::super::MAX_COMPOSITE_LAYERS)
        );
        assert!(ring_capacity_for(super::super::MAX_COMPOSITE_LAYERS + 1).is_err());
    }
}
