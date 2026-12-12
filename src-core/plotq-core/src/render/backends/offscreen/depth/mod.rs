//! Ordered MSAA depth route for translucent 2D lines (experimental).
//!
//! One MSAA4 `Rgba8Unorm` color target, one same-size MSAA4 `Depth32Float`
//! target and one single-sample `Rgba8Unorm` resolve target are reused across
//! frames. Every ordered slot receives a constant depth derived from its painter
//! rank, so all primitives of one artist own the same sample and later artists
//! blend exactly once per sample. The final resolve happens once. The
//! independent Raw MSAA Resolve Probe measured the resolve over 24 cases
//! (`ce9bd32:reports/2026-11-15-raw-msaa-resolve-contract.md`): it averages each
//! channel of the four samples with no alpha division, so the resolve stores
//! exactly the representation the fragment stage wrote.
//!
//! That representation is fixed: the fragment stage writes
//! `encoded * alpha`, the fixed premultiplied Source-over blend accumulates it
//! and the resolve preserves it, so the resolve holds sRGB-encoded
//! **premultiplied** bytes. [`DEPTH_COLOR_REPRESENTATION`] is the single truth
//! every consumer reads; no probe is pending and no representation choice
//! remains.
//!
//! The route borrows the renderer's existing device, queue and
//! [`crate::render::primitives::stroke::LineRenderer`]. It never creates a second device and
//! never performs a readback or a queue wait on the draw path.
//!
//! Support is deliberately narrow: MSAA4, any background alpha including a
//! fully transparent one, solid lines and `Path2D` curves, constant per-artist
//! color/alpha and clip. Gradients, per-point color, analytic coverage and 3D
//! are outside this route and must stay on the old path or be rejected
//! explicitly.

mod present;
mod route;
mod select;
mod targets;

/// Background clear encoding for the depth target.
///
/// The single truth now lives in [`crate::render::core::target::clear`]; this
/// path keeps the route's historical import sites compiling during the
/// core/primitives decoupling.
pub(crate) use crate::render::core::target::encoded_clear;
pub(crate) use present::DepthPresent;
pub use route::DepthFrameReport;
pub(crate) use route::DepthRoute;
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
pub(crate) use route::SceneEncoding;
pub use select::{DepthUnsupported, check_slots, check_support};

/// Painter-rank capacity of the depth encoding.
///
/// The depth is `1 - (rank + 1) / RANK_CAP`; ranks `0..RANK_CAP` are valid.
pub const RANK_CAP: u32 = 65_536;

/// Format of the depth route's colour attachments and its single-sample
/// resolve.
///
/// The resolve is the final colour result every consumer reads. It is not an
/// sRGB format, so the fragment stages write sRGB-encoded bytes themselves and
/// a consumer must not encode them again. The single truth lives in
/// [`crate::render::core::target::contract::COLOR_FORMAT`]; this constant
/// keeps the route's historical consumer paths compiling.
pub const DEPTH_COLOR_FORMAT: wgpu::TextureFormat =
    crate::render::core::target::contract::COLOR_FORMAT;

/// How the depth route's final resolve stores its alpha channel.
///
/// This is the single colour truth the build pins: the fragment stage writes
/// `encoded * alpha`, the fixed premultiplied Source-over blend accumulates
/// it and the probe-verified MSAA resolve averages each channel without an
/// alpha division, so the stored RGB is the authored colour scaled by
/// coverage. Text, present and export all read this value through
/// [`crate::render::core::target::FinalColorTarget`] instead of assuming one.
/// The single truth lives in
/// [`crate::render::core::target::contract::DEFAULT_REPRESENTATION`]; this
/// constant keeps the route's historical consumer paths compiling.
pub const DEPTH_COLOR_REPRESENTATION: crate::render::core::target::contract::ColorRepresentation =
    crate::render::core::target::contract::DEFAULT_REPRESENTATION;

#[cfg(test)]
mod rank_cap_contract {
    /// The instance descriptor ABI duplicates this cap by literal (a primitive
    /// must not import the backend tree); this test pins the two literals.
    /// See `primitives::stroke::instanced::descriptor`.
    #[test]
    fn rank_cap_is_the_instance_descriptor_cap() {
        assert_eq!(super::RANK_CAP, 65_536);
    }
}
