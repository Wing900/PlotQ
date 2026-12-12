//! Device-independent chart solving and data-to-display mappings.

pub mod axes;
pub mod axis;
mod line_preview;
mod transform;

pub use axes::{AxesError, AxesRequest, AxesSolution, solve_axes};
pub use axis::{
    AutoLocator, AxisError, AxisRange, FormattedTicks, MAX_TICKS, MaxNLocator, OffsetMode, Prune,
    ScalarFormatter,
};
pub use line_preview::LinePreview;
pub use transform::{LinearTransform, TransformError};

pub mod camera3d;

pub mod scatter3d;
