//! Separable built-in scale operations shared by ranges and geometry.

use super::{AxisError, AxisRange};
pub mod builtin;

/// Reversible data-to-display mapping for one independent axis.
///
/// Both intervals retain their direction, supporting reversed axes and
/// top-left-origin targets without a separate projection or Python inversion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisTransform {
    scale: Scale,
    scaled_origin: f64,
    scaled_span: f64,
    display_origin: f64,
    display_span: f64,
}

impl AxisTransform {
    /// Return the scaled-coordinate affine coefficients [scale, translation].
    ///
    /// Composition follows BboxTransformTo * BboxTransformFrom operation order.
    /// Consumers comparing small projected displacements must use one shared
    /// affine evaluation rather than mix origin-subtracted and matrix forms.
    pub fn affine_coefficients(self) -> Result<[f64; 2], AxisError> {
        let inverse_span = 1.0 / self.scaled_span;
        Ok([
            finite(self.display_span * inverse_span)?,
            finite(self.display_span * (-self.scaled_origin * inverse_span) + self.display_origin)?,
        ])
    }

    /// Build a finite, nondegenerate mapping in scaled space.
    pub fn new(scale: Scale, data: AxisRange, display: AxisRange) -> Result<Self, AxisError> {
        let scaled_origin = scale.forward(data.min())?;
        let scaled_span = scale.forward(data.max())? - scaled_origin;
        let display_span = display.max() - display.min();
        if !scaled_span.is_finite() || scaled_span == 0.0 || display_span == 0.0 {
            return Err(AxisError::InvalidParameter {
                name: "transform span",
            });
        }
        Ok(Self {
            scale,
            scaled_origin,
            scaled_span,
            display_origin: display.min(),
            display_span,
        })
    }

    /// Project a data coordinate without clipping to the view.
    pub fn map(self, value: f64) -> Result<f64, AxisError> {
        finite(
            (self.scale.forward(value)? - self.scaled_origin) / self.scaled_span
                * self.display_span
                + self.display_origin,
        )
    }

    /// Resolve a display coordinate to data, including coordinates outside the view.
    pub fn inverse(self, value: f64) -> Result<f64, AxisError> {
        self.scale.inverse(
            (value - self.display_origin) / self.display_span * self.scaled_span
                + self.scaled_origin,
        )
    }
}

/// A validated, invertible data-axis scale.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Scale {
    /// Unscaled data coordinates.
    #[default]
    Linear,
    /// Logarithmic data coordinates; construct with [`Scale::log`].
    Log(LogScale),
}

/// Validated logarithm base, independent of the nonpositive geometry policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogScale {
    base: f64,
}

impl Scale {
    /// Build a logarithmic scale with a positive finite base other than one.
    pub fn log(base: f64) -> Result<Self, AxisError> {
        if !base.is_finite() || base <= 0.0 || base == 1.0 {
            return Err(AxisError::InvalidParameter { name: "log base" });
        }
        Ok(Self::Log(LogScale { base }))
    }

    /// Transform a coordinate. Nonpositive log input is an explicit error;
    /// masked/clipped geometry policies are handled by geometry consumers.
    pub fn forward(self, value: f64) -> Result<f64, AxisError> {
        if !value.is_finite() || matches!(self, Self::Log(_)) && value <= 0.0 {
            return Err(AxisError::InvalidParameter {
                name: "scale input",
            });
        }
        let result = match self {
            Self::Linear => value,
            Self::Log(log) => match log.base {
                10.0 => value.log10(),
                2.0 => value.log2(),
                base if base == std::f64::consts::E => value.ln(),
                base => value.ln() / base.ln(),
            },
        };
        finite(result)
    }

    /// Invert a transformed coordinate with explicit overflow/underflow errors.
    pub fn inverse(self, value: f64) -> Result<f64, AxisError> {
        if !value.is_finite() {
            return Err(AxisError::InvalidParameter {
                name: "scale input",
            });
        }
        let result = match self {
            Self::Linear => value,
            Self::Log(log) => log.base.powf(value),
        };
        if matches!(self, Self::Log(_)) && result == 0.0 {
            return Err(AxisError::NumericLimit {
                operation: "inverse scale underflow",
            });
        }
        finite(result)
    }
}

impl LogScale {
    /// Return the validated logarithm base.
    pub fn base(self) -> f64 {
        self.base
    }
}

fn finite(value: f64) -> Result<f64, AxisError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(AxisError::NumericLimit {
            operation: "scale transform",
        })
    }
}
