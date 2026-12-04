//! Recoverable failures while assembling one linear Axes.
use std::fmt;

use super::AxisName;
use crate::solve::{AxisError, TransformError};

/// Recoverable failure from [`super::solve_axes`] or [`super::AxesRequest`].
///
/// Parameters that were rejected before any allocation carry a static name.
/// Failures from the shared locator/formatter or the f64 linear transform are
/// wrapped unchanged so callers keep the precise upstream reason.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AxesError {
    /// Canvas width or height is zero physical pixels.
    EmptyCanvas,
    /// Canvas resolution scale is NaN, infinite or not positive.
    InvalidDpi {
        /// Rejected value.
        dpi: f64,
    },
    /// Axes rectangle edges are non-finite, its width/height are not positive,
    /// or an edge sum overflowed f64.
    InvalidAxesRect,
    /// The axes rectangle is not completely inside the canvas.
    AxesRectOutsideCanvas,
    /// A linear view range is finite but has zero span.
    ///
    /// The first slice refuses degenerate ranges explicitly instead of
    /// expanding them into a different autoscale.
    DegenerateRange {
        /// Axis whose view is degenerate.
        axis: AxisName,
    },
    /// A point-space style length is negative, non-finite, or overflows when
    /// converted to physical pixels.
    InvalidStyleParameter {
        /// Rejected parameter, for example `"tick_length"`.
        name: &'static str,
    },
    /// A shared-formatter setting is outside the range the formatter can
    /// represent, for example an unrepresentable power of ten.
    InvalidFormatterParameter {
        /// Rejected parameter, `"power_limits"` or `"offset_threshold"`.
        name: &'static str,
    },
    /// The shared linear locator or scalar formatter failed.
    Axis(AxisError),
    /// The shared f64 data-to-display mapping failed.
    Transform(TransformError),
}

impl fmt::Display for AxesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCanvas => write!(f, "canvas dimensions must be positive"),
            Self::InvalidDpi { dpi } => write!(f, "invalid canvas dpi: {dpi}"),
            Self::InvalidAxesRect => {
                write!(
                    f,
                    "axes rectangle must be finite with positive width and height"
                )
            }
            Self::AxesRectOutsideCanvas => {
                write!(f, "axes rectangle must lie completely inside the canvas")
            }
            Self::DegenerateRange { axis } => write!(f, "{axis} view span must be nonzero"),
            Self::InvalidStyleParameter { name } => {
                write!(f, "invalid axis style parameter {name}")
            }
            Self::InvalidFormatterParameter { name } => {
                write!(f, "invalid axis formatter parameter {name}")
            }
            Self::Axis(error) => write!(f, "axis solve failed: {error}"),
            Self::Transform(error) => write!(f, "axes mapping failed: {error}"),
        }
    }
}

impl std::error::Error for AxesError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Axis(error) => Some(error),
            Self::Transform(error) => Some(error),
            Self::EmptyCanvas
            | Self::InvalidDpi { .. }
            | Self::InvalidAxesRect
            | Self::AxesRectOutsideCanvas
            | Self::DegenerateRange { .. }
            | Self::InvalidStyleParameter { .. }
            | Self::InvalidFormatterParameter { .. } => None,
        }
    }
}

impl From<AxisError> for AxesError {
    fn from(error: AxisError) -> Self {
        Self::Axis(error)
    }
}

impl From<TransformError> for AxesError {
    fn from(error: TransformError) -> Self {
        Self::Transform(error)
    }
}
