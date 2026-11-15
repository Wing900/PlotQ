//! GPU polyline route: CPU preparation, resident buffers and static WGSL draw.
//!
//! The route covers 2D linear or reversed axes, opaque colors, Butt/Square/Round
//! caps, Miter/Bevel/Round joins, explicit miter-limit fallback and the outer
//! target's MSAA. It never owns a window, device or queue. The outer renderer
//! creates the render pass, performs the single frame clear and owns the MSAA
//! resolve; this module only encodes into that existing pass.
//!
//! Square caps reuse the segment strip's terminal cross-sections: the first
//! run edge moves backward and the last edge moves forward by half the screen
//! width along the segment direction. No extra vertices or draw calls are
//! added. Round caps and joins add a triangle-list disc pass; points and run
//! ids remain resident.

#[cfg(feature = "experimental-composite")]
mod coverage;
mod curve;
mod dash;
#[cfg(feature = "experimental-depth")]
mod depth;
mod draw_ranges;
mod error;
mod frame;
mod instanced;
mod pipeline;
mod prepare;
mod renderer;
pub(crate) mod resources;
mod round_geometry;
mod types;

pub use curve::CurveStatus;
pub use curve::{
    AGG_CURVE_TOLERANCE_PX, CurveCommand, CurveLimits, CurvePreparer, CurveTolerance,
    DEFAULT_CURVE_TOLERANCE_PX, DEFAULT_MAX_CURVE_COMMANDS, DEFAULT_MAX_CURVE_POINTS,
    DEFAULT_MAX_SEGMENTS_PER_CURVE, DEFAULT_MAX_SUBDIVISION_DEPTH, MAX_SUBDIVISION_DEPTH,
    PrepareCurveOutcome, PreparedCurve,
};
pub use dash::{LineDash, MAX_DASH_INTERVALS};
#[cfg(feature = "experimental-depth")]
pub use frame::PrepareProbe;
pub use frame::{
    LineComputeStats, LineDrawStats, LineEncodeStats, LineFramePlan, LineFrameStats,
    LineRendererInstance, LineSlotKind,
};
pub(crate) use frame::{SlotEncode, SlotEncodeOutcome};
pub use instanced::LineInstancing;
#[cfg(feature = "experimental-depth")]
pub(crate) use instanced::slot_draws_instanced;
pub use pipeline::LineTargetInfo;
pub use prepare::{
    LinePrecision, LinePreparer, LineView, PrepareLimits, PrepareOutcome, PreparedLine,
};
pub use resources::LineResourcePlan;

pub use error::LineError;
// Per-slot coverage interface for the opt-in transparent frame executor. The
// adapter re-issues resident geometry through the coverage pipelines; the
// stages are built once per frame from the executor's pipeline set.
#[cfg(feature = "experimental-composite")]
pub(crate) use coverage::LineCoverageSource;
#[cfg(feature = "experimental-depth")]
pub(crate) use depth::{DepthPipelineConfig, DepthStages};
#[cfg(feature = "experimental-composite")]
pub(crate) use renderer::CoverageStages;
pub use renderer::LineRenderer;
pub use types::{
    CurveRenderRequest, LineAppearance, LineCap, LineCapabilities, LineJoin, LineRenderRequest,
    LineSupport,
};

#[cfg(test)]
mod tests;
