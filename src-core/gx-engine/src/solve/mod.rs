//! Device-independent chart solving and data-to-display mappings.

pub mod axis;
mod transform;

pub use axis::{
    AutoLocator, AxisError, AxisRange, FormattedTicks, MAX_TICKS, MaxNLocator, OffsetMode, Prune,
    ScalarFormatter,
};
pub use transform::{LinearTransform, TransformError};
