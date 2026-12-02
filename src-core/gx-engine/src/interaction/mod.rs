//! Experimental, device-independent point editing and candidate selection.
//!
//! The owner supplies immutable snapshots and authoritative acknowledgments.
//! An editor holds one sparse preview; it never mutates the source model.
//! IDs must not be reused within the owning session. Route replies to the same
//! editor instance that produced the proposal; request IDs are editor-local.
//! Hosts cancel on focus/viewport/session changes and call `invalidate` on
//! external data changes. No window, GPU, timer or Python dependencies live here.
mod edit;
mod motion;
mod selection;
pub use edit::{Editor, Phase, Proposal, Reply, Resolution, Snapshot};
pub use motion::{MotionMailbox, MotionStats};
#[cfg(test)]
mod motion_tests;
pub use selection::Candidates;
#[cfg(test)]
mod tests;

mod screen_index;
pub use screen_index::{PickError, ScreenIndex, ScreenPoint, linear_pick};
#[cfg(test)]
mod screen_index_tests;

/// Pure standard 3D camera navigation and ordered shared-axis proposals.
pub mod navigation3d;
