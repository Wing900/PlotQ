//! Continuous clip rectangle in PlotQ display pixels.
use super::{ClipEdge, ClipError};

/// Axis-aligned clip rectangle in PlotQ display pixels.
///
/// Edges are `f64` physical pixels with a bottom-left origin and `+y` up, the
/// same space as the GPU line renderer's points. Edges are continuous
/// boundaries, not pixel indices; integer snapping happens in resolution.
/// Values are already scaled by DPI; this type never applies a DPI or point
/// conversion.
///
/// Construction normalises reversed edges by swapping each axis, matching
/// `agg::rect_base::normalize` (`extern/agg24-svn/include/agg_basics.h:298`).
/// Inverted Matplotlib axes legitimately produce `x0 > x1`. Non-finite edges
/// are rejected instead of reaching an integer cast.
///
/// A zero-width or zero-height rectangle is accepted here and resolves to
/// [`super::ClipOutcome::Empty`]; it can never become a zero-sized scissor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRect {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl ClipRect {
    /// Build a clip rectangle from four display-space edges in physical pixels.
    ///
    /// The order of arguments is `(min_x, min_y, max_x, max_y)` before
    /// normalisation; reversed input is swapped per axis.
    ///
    /// # Errors
    ///
    /// Returns [`ClipError::NonFiniteEdge`] for NaN or an infinity on any edge,
    /// identifying the first rejected edge in `min_x`, `min_y`, `max_x`,
    /// `max_y` order.
    pub fn from_display_pixels(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Self, ClipError> {
        check_finite(ClipEdge::MinX, x0)?;
        check_finite(ClipEdge::MinY, y0)?;
        check_finite(ClipEdge::MaxX, x1)?;
        check_finite(ClipEdge::MaxY, y1)?;
        Ok(Self {
            min_x: x0.min(x1),
            min_y: y0.min(y1),
            max_x: x0.max(x1),
            max_y: y0.max(y1),
        })
    }

    /// Left edge in display pixels.
    pub const fn min_x(self) -> f64 {
        self.min_x
    }

    /// Bottom edge in display pixels.
    pub const fn min_y(self) -> f64 {
        self.min_y
    }

    /// Right edge in display pixels.
    pub const fn max_x(self) -> f64 {
        self.max_x
    }

    /// Top edge in display pixels.
    pub const fn max_y(self) -> f64 {
        self.max_y
    }

    /// Width in display pixels; zero for a degenerate rectangle.
    pub fn width(self) -> f64 {
        self.max_x - self.min_x
    }

    /// Height in display pixels; zero for a degenerate rectangle.
    pub fn height(self) -> f64 {
        self.max_y - self.min_y
    }

    /// Whether either axis has zero extent.
    pub fn is_degenerate(self) -> bool {
        self.max_x == self.min_x || self.max_y == self.min_y
    }
}

fn check_finite(edge: ClipEdge, value: f64) -> Result<(), ClipError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(ClipError::NonFiniteEdge { edge, value })
    }
}
