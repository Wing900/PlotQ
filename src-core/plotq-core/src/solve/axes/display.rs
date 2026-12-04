//! Reusable display-space value types for the axes solution.
//!
//! Coordinates are `f64` physical pixels in PlotQ display space: bottom-left
//! origin, `+y` up, DPR already applied. These primitives carry no device,
//! pipeline or font state and are independent of the axes algorithm.
/// A solved point in PlotQ display space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayPoint {
    x_px: f64,
    y_px: f64,
}

impl DisplayPoint {
    pub(crate) fn new(x_px: f64, y_px: f64) -> Self {
        Self { x_px, y_px }
    }

    /// Horizontal coordinate in physical pixels.
    pub fn x_px(self) -> f64 {
        self.x_px
    }

    /// Vertical coordinate in physical pixels.
    pub fn y_px(self) -> f64 {
        self.y_px
    }
}

/// A straight display-space segment given by its two endpoints.
///
/// The endpoint order follows the source that produced it; consumers that
/// only stroke the segment can ignore the order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplaySegment {
    start: DisplayPoint,
    end: DisplayPoint,
}

impl DisplaySegment {
    pub(crate) fn new(start: DisplayPoint, end: DisplayPoint) -> Self {
        Self { start, end }
    }

    /// First endpoint.
    pub fn start(self) -> DisplayPoint {
        self.start
    }

    /// Second endpoint.
    pub fn end(self) -> DisplayPoint {
        self.end
    }

    /// Euclidean length in physical pixels.
    pub fn length_px(self) -> f64 {
        let dx = self.end.x_px - self.start.x_px;
        let dy = self.end.y_px - self.start.y_px;
        dx.hypot(dy)
    }
}
