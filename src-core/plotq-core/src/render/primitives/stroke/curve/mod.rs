//! GPU curve flattening and stroke wiring.
//!
//! CPU preparation validates commands, encodes anchor-local cubic controls and
//! plans a conservative leaf bound. Compute passes count screen-space leaves,
//! prefix-sum them and emit a resident polyline; the existing line segment,
//! join and round-cap pipelines consume that polyline through indirect draws.

mod buffers;
mod encoding;
mod pipeline;
mod prepare;
mod resources;
mod types;

pub use resources::CurveStatus;
pub use types::{
    AGG_CURVE_TOLERANCE_PX, CurveCommand, CurveLimits, CurveTolerance, DEFAULT_CURVE_TOLERANCE_PX,
    DEFAULT_MAX_CURVE_COMMANDS, DEFAULT_MAX_CURVE_POINTS, DEFAULT_MAX_SEGMENTS_PER_CURVE,
    DEFAULT_MAX_SUBDIVISION_DEPTH, MAX_SUBDIVISION_DEPTH,
};

pub(crate) use resources::{
    CURVE_STATS_BYTES, CurvePending, CurveResources, CurveUpdate, CurveUpdateInput,
    GENERATED_POINT_STRIDE_BYTES,
};

pub use prepare::{CurvePreparer, PrepareCurveOutcome, PreparedCurve};

pub(crate) use pipeline::{CurvePipelines, create_pipelines};
