//! Prepared stroke-frame contracts.
//!
//! Identity, observation counters and the immutable frame plan live in
//! separate modules. This facade preserves the historical \`frame::*\` paths.

mod identity;
mod plan;
mod stats;

pub use identity::LineRendererInstance;
pub(crate) use identity::{FrameAlphaMode, check_plan_binding, check_plan_owner};
pub use plan::LineFramePlan;
pub(crate) use plan::{DrawTarget, PlannedCurve, PlannedLine};
#[cfg(feature = "experimental-depth")]
pub use stats::PrepareProbe;
pub use stats::{LineComputeStats, LineDrawStats, LineEncodeStats, LineFrameStats, LineSlotKind};
pub(crate) use stats::{SlotEncode, SlotEncodeOutcome};

#[cfg(test)]
mod tests;
