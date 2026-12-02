//! Built-in scale transforms, independent of locator/range policies.
use super::{AxisError, Scale, finite};

/// Raw parameter declaration for standard built-in transforms.
#[derive(Clone, Copy, Debug)]
pub enum BuiltinTransform {
    /// Linear or logarithmic validated separable mapping.
    Separable(Scale),
    /// Symmetric logarithm with a linear central interval.
    SymLog {
        /// Logarithm base (> 1).
        base: f64,
        /// Positive central threshold.
        threshold: f64,
        /// Positive size of the linear interval.
        linear_scale: f64,
    },
    /// Inverse hyperbolic sine with positive linear width.
    Asinh {
        /// Width of the central linear region.
        width: f64,
    },
    /// Base-ten odds transform on the open unit interval.
    Logit,
}
impl BuiltinTransform {
    /// Transform data metadata with standard IEEE and nonpositive policies.
    /// Unlike range-domain limiting, clipping changes only transformed values.
    pub fn forward_data(self, value: f64, clip: bool) -> Result<f64, AxisError> {
        match self {
            Self::Separable(Scale::Linear) => Ok(value),
            Self::Separable(Scale::Log(log)) => {
                if value <= 0. && clip {
                    return Ok(-1000.);
                }
                Ok(if log.base() == 10. {
                    value.log10()
                } else if log.base() == 2. {
                    value.log2()
                } else {
                    value.ln() / log.base().ln()
                })
            }
            Self::Logit => {
                if clip && value <= 0. {
                    return Ok(-1000.);
                }
                if clip && value >= 1. {
                    return Ok(1000.);
                }
                Ok((value / (1. - value)).log10())
            }
            _ if !value.is_finite() => Ok(value),
            _ => self.forward(value),
        }
    }

    /// Invert finite transformed coordinates. Underflow endpoints are retained
    /// for the standard scale-domain limiting stage.
    pub fn inverse(self, value: f64) -> Result<f64, AxisError> {
        finite(value)?;
        match self {
            Self::Separable(Scale::Linear) => Ok(value),
            Self::Separable(Scale::Log(log)) => finite(log.base().powf(value)),
            Self::SymLog {
                base,
                threshold,
                linear_scale,
            } => {
                self.forward(0.)?;
                let adjustment = linear_scale / (1. - base.recip());
                finite(if value.abs() <= threshold * adjustment {
                    value / adjustment
                } else {
                    value.signum() * threshold * base.powf(value.abs() / threshold - adjustment)
                })
            }
            Self::Asinh { width } => {
                self.forward(0.)?;
                finite(width * (value / width).sinh())
            }
            Self::Logit => finite(1. / (1. + 10_f64.powf(-value))),
        }
    }
    /// Apply the standard built-in scale domain limiter to a directed pair.
    pub fn limit_range(self, mut limits: [f64; 2], minpos: f64) -> [f64; 2] {
        match self {
            Self::Separable(Scale::Log(_)) => {
                let minimum = if minpos.is_finite() { minpos } else { 1e-300 };
                for value in &mut limits {
                    if *value <= 0. {
                        *value = minimum;
                    }
                }
            }
            Self::Logit => {
                let minimum = if minpos.is_finite() { minpos } else { 1e-7 };
                if limits[0] <= 0. {
                    limits[0] = minimum;
                }
                if limits[1] >= 1. {
                    limits[1] = 1. - minimum;
                }
            }
            _ => {}
        }
        limits
    }
    /// Transform a finite value, rejecting invalid parameters/domain.
    pub fn forward(self, value: f64) -> Result<f64, AxisError> {
        finite(value)?;
        match self {
            Self::Separable(scale) => scale.forward(value),
            Self::SymLog {
                base,
                threshold,
                linear_scale,
            } => {
                if !base.is_finite()
                    || base <= 1.
                    || !threshold.is_finite()
                    || threshold <= 0.
                    || !linear_scale.is_finite()
                    || linear_scale <= 0.
                {
                    return Err(AxisError::InvalidParameter {
                        name: "symlog parameters",
                    });
                }
                let adjustment = linear_scale / (1. - base.recip());
                finite(if value.abs() <= threshold {
                    value * adjustment
                } else {
                    value.signum()
                        * threshold
                        * (adjustment + (value.abs() / threshold).ln() / base.ln())
                })
            }
            Self::Asinh { width } => {
                if !width.is_finite() || width <= 0. {
                    return Err(AxisError::InvalidParameter {
                        name: "asinh width",
                    });
                }
                finite(width * (value / width).asinh())
            }
            Self::Logit => {
                if !(0. < value && value < 1.) {
                    return Err(AxisError::InvalidParameter {
                        name: "logit input",
                    });
                }
                finite((value / (1. - value)).log10())
            }
        }
    }
}
