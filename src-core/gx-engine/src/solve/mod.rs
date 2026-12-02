//! Device-independent chart solving and data-to-display mappings.

pub mod axes;
pub mod aspect;
pub mod axis;
pub mod date;
pub mod range;
pub mod scale;
pub mod subplot;
mod transform;

pub use axes::{AxesError, AxesRequest, AxesSolution, solve_axes};
pub use axis::{
    AutoLocator, AxisError, AxisRange, FormattedTicks, MAX_TICKS, MaxNLocator, OffsetMode, Prune,
    ScalarFormatter,
};
pub use transform::{LinearTransform, TransformError};

pub mod camera3d;

pub mod scatter3d;

#[cfg(test)]
mod layout_tests;

/// Directed transformed corner reductions.
pub mod bounds;
