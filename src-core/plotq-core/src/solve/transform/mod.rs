use std::fmt;

use crate::model::Point2;

/// Recoverable errors for the initial axis-aligned linear mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformError {
    /// Endpoints or their difference are non-finite, or the span is zero.
    InvalidRange {
        /// Axis name, x or y.
        axis: &'static str,
    },
    /// Display width/height must be positive and finite.
    InvalidViewport,
    /// The mapping requires a finite input pair.
    NonFiniteInput,
    /// The f64 mapping overflowed; coordinates must never be silently clamped.
    NonFiniteOutput,
}

impl fmt::Display for TransformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRange { axis } => write!(f, "invalid finite nonzero {axis} range"),
            Self::InvalidViewport => write!(f, "viewport dimensions must be finite and positive"),
            Self::NonFiniteInput => write!(f, "transform input contains a non-finite coordinate"),
            Self::NonFiniteOutput => write!(f, "data-to-display transform overflowed"),
        }
    }
}

impl std::error::Error for TransformError {}

/// f64 mapping from linear data ranges to bottom-left-origin display pixels.
///
/// Range endpoints map to 0 and viewport size. Reversed ranges are supported.
/// The data origin is subtracted before scaling, preserving small differences
/// on large offsets to the extent already representable by the input f64.
/// This type does not clip, apply log scales, offset an axes rectangle or use DPR.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearTransform {
    origin: Point2,
    span: Point2,
    viewport: Point2,
}

impl LinearTransform {
    /// Validate ranges and viewport, expressed in actual display pixels.
    pub fn new(x: [f64; 2], y: [f64; 2], viewport: Point2) -> Result<Self, TransformError> {
        for (axis, range) in [("x", x), ("y", y)] {
            let span = range[1] - range[0];
            if !range.iter().all(|v| v.is_finite()) || !span.is_finite() || span == 0.0 {
                return Err(TransformError::InvalidRange { axis });
            }
        }
        if !viewport.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(TransformError::InvalidViewport);
        }
        Ok(Self {
            origin: [x[0], y[0]],
            span: [x[1] - x[0], y[1] - y[0]],
            viewport,
        })
    }

    /// Apply axis-wise scale then translation before this mapping, without
    /// re-encoding source points. Negative scales reflect the corresponding axis.
    pub fn with_local_transform(
        &self,
        scale: Point2,
        offset: Point2,
    ) -> Result<Self, TransformError> {
        let mut mapping = *self;
        for (i, axis) in ["x", "y"].into_iter().enumerate() {
            if !scale[i].is_finite() || scale[i] == 0.0 || !offset[i].is_finite() {
                return Err(TransformError::InvalidRange { axis });
            }
            mapping.origin[i] = (self.origin[i] - offset[i]) / scale[i];
            mapping.span[i] = self.span[i] / scale[i];
            if !mapping.origin[i].is_finite()
                || !mapping.span[i].is_finite()
                || mapping.span[i] == 0.0
            {
                return Err(TransformError::InvalidRange { axis });
            }
        }
        Ok(mapping)
    }

    /// Map a finite point without reducing precision to f32 or clipping.
    pub fn map(&self, point: Point2) -> Result<Point2, TransformError> {
        if !point.iter().all(|v| v.is_finite()) {
            return Err(TransformError::NonFiniteInput);
        }
        let mapped = [
            ((point[0] - self.origin[0]) / self.span[0]) * self.viewport[0],
            ((point[1] - self.origin[1]) / self.span[1]) * self.viewport[1],
        ];
        if !mapped.iter().all(|v| v.is_finite()) {
            return Err(TransformError::NonFiniteOutput);
        }
        Ok(mapped)
    }

    /// Return the data-space origin used by the mapping.
    pub fn data_origin(&self) -> Point2 {
        self.origin
    }

    /// Return the signed data-space span used by the mapping.
    pub fn data_span(&self) -> Point2 {
        self.span
    }

    /// Return the physical display extent used by this mapping.
    pub fn viewport(&self) -> Point2 {
        self.viewport
    }
}
