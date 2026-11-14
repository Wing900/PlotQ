//! Instanced short-line fast path for the ordered depth route.
//!
//! A two-point, finite, distinct, Butt-capped solid line with a positive width
//! and straight alpha in `[0, 1]` needs one triangle strip of twelve vertices and
//! no join or cap geometry. This module owns the pieces that make such a line
//! drawable in one instanced batch:
//!
//! | submodule | owns | holds state |
//! |---|---|---|
//! | [`descriptor`] | the Rust/WGSL descriptor ABI and its 64-byte encoding | none |
//! | [`classify`] | which prepared lines qualify, and their per-artist values | none |
//! | [`resources`] | descriptor buffer, bind group, generations, resident copy | yes |
//! | [`pipeline`] | bind group layout and the depth pipeline | layout only |
//!
//! Every other line keeps the existing per-artist encoder: a longer polyline, a
//! Square or Round cap, a zero-length line or a dash artist is reported as a
//! legacy reason and draws through [`super::LineRenderer::encode_slot_depth`].
//!
//! The pipeline object belongs to the depth route, which is the only place that
//! knows the depth format and compare function.

mod classify;
#[cfg(feature = "experimental-depth")]
mod descriptor;
#[cfg(feature = "experimental-depth")]
mod pipeline;
#[cfg(feature = "experimental-depth")]
mod resources;

pub(crate) use classify::srgb_to_linear;
#[cfg(feature = "experimental-depth")]
pub(crate) use classify::{InstancedLine, legacy_reason, slot_draws_instanced};
#[cfg(feature = "experimental-depth")]
pub(crate) use descriptor::InstanceDescriptor;
#[cfg(feature = "experimental-depth")]
pub(crate) use pipeline::create_pipeline;
#[cfg(feature = "experimental-depth")]
pub(crate) use resources::InstancedState;

/// Vertices one instance emits: two nodes of six triangle-strip corners.
#[cfg(feature = "experimental-depth")]
pub(crate) const INSTANCE_VERTICES: u32 = 12;

/// Product Off/On switch for the instanced short-line fast path.
///
/// `Off` is the default so an existing caller keeps the per-artist encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineInstancing {
    /// Encode every slot through the per-artist depth path.
    #[default]
    Off,
    /// Encode qualifying short lines as instanced batches.
    On,
}
