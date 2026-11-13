//! Ordered MSAA depth route for translucent 2D lines (experimental).
//!
//! One MSAA4 `Rgba8Unorm` color target, one same-size MSAA4 `Depth32Float`
//! target and one single-sample `Rgba8Unorm` resolve target are reused across
//! frames. Every ordered slot receives a constant depth derived from its painter
//! rank, so all primitives of one artist own the same sample and later artists
//! blend exactly once per sample. The color target stores sRGB-encoded
//! premultiplied bytes and the final resolve happens once.
//!
//! The route borrows the renderer's existing device, queue and
//! [`crate::render::line::LineRenderer`]. It never creates a second device and
//! never performs a readback or a queue wait on the draw path.
//!
//! Support is deliberately narrow: MSAA4, an opaque background, solid lines and
//! `Path2D` curves, constant per-artist color/alpha and clip. Dash, gradients,
//! per-point color, analytic coverage and 3D are outside this route and must
//! stay on the old path or be rejected explicitly.

mod present;
mod route;
mod select;
mod targets;

use std::fmt;

pub(crate) use present::DepthPresent;
pub use route::DepthFrameReport;
pub(crate) use route::{DepthRoute, encoded_clear};
#[cfg(feature = "experimental-composite")]
pub(crate) use select::check_layer_overrides;
pub use select::{DepthUnsupported, check_slots, check_support};

/// Painter-rank capacity of the depth encoding.
///
/// The depth is `1 - (rank + 1) / RANK_CAP`; ranks `0..RANK_CAP` are valid.
pub const RANK_CAP: u32 = 65_536;

/// Route selection for a translucent frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransparentStrategy {
    /// Keep the historical per-artist coverage/composite path.
    #[default]
    Composite,
    /// Force the ordered MSAA depth route; unsupported frames return an error.
    OrderedMsaa,
    /// Use the depth route when the frame is supported, otherwise composite.
    Auto,
}

/// Route actually used by one translucent frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransparentRoute {
    /// Historical coverage/composite path.
    Composite,
    /// Ordered MSAA depth path.
    OrderedMsaa,
}

/// Observable result of one translucent frame.
#[derive(Debug)]
pub struct TransparentFrameResult {
    /// Route that encoded the frame.
    pub route: TransparentRoute,
    /// Why `Auto` kept the frame on the composite path.
    pub fallback: Option<DepthUnsupported>,
    /// Depth counters when [`Self::route`] is [`TransparentRoute::OrderedMsaa`].
    pub depth_report: Option<DepthFrameReport>,
    /// Composite counters when [`Self::route`] is [`TransparentRoute::Composite`].
    #[cfg(feature = "experimental-composite")]
    pub composite_report: Option<crate::render::composite::FrameReport>,
}

impl fmt::Display for TransparentRoute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Composite => f.write_str("composite"),
            Self::OrderedMsaa => f.write_str("ordered-msaa"),
        }
    }
}
