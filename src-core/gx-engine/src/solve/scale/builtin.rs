//! Built-in scale transforms, independent of locator/range policies.
use super::{AxisError, Scale, finite};

/// Scale domain limiting with scalar replacement metadata for source adapters.
#[derive(Clone, Copy, Debug)]
pub struct LimitedRange {
    /// Limited endpoints, retaining their input order.
    pub limits: [f64; 2],
    /// Whether each endpoint was replaced by the scale's minimum-positive rule.
    pub replaced: [bool; 2],
    /// Whether the minimum-positive input required the builtin default.
    pub minimum_defaulted: bool,
}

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
        finite(self.inverse_data(value)?)
    }

    /// Inverse metadata coordinates with IEEE outputs retained for the next API stage.
    pub fn inverse_data(self, value: f64) -> Result<f64, AxisError> {
        self.inverse_data_with_linear_boundary(value, None)
    }

    /// Invert with an explicitly declared symmetric-log branch boundary.
    /// User transform callbacks may supply this boundary before the native stage.
    pub fn inverse_data_with_linear_boundary(
        self,
        value: f64,
        linear_boundary: Option<f64>,
    ) -> Result<f64, AxisError> {
        match self {
            Self::Separable(Scale::Linear) => Ok(value),
            Self::Separable(Scale::Log(log)) => Ok(log.base().powf(value)),
            Self::SymLog {
                base,
                threshold,
                linear_scale,
            } => {
                self.forward(0.)?;
                let adjustment = linear_scale / (1. - base.recip());
                Ok(
                    if value.abs() <= linear_boundary.unwrap_or(threshold * adjustment) {
                        value / adjustment
                    } else {
                        value.signum() * threshold * base.powf(value.abs() / threshold - adjustment)
                    },
                )
            }
            Self::Asinh { width } => {
                self.forward(0.)?;
                Ok(width * (value / width).sinh())
            }
            Self::Logit => Ok(1. / (1. + 10_f64.powf(-value))),
        }
    }
    /// Apply the standard built-in scale domain limiter to a directed pair.
    pub fn limit_range(self, limits: [f64; 2], minpos: f64) -> [f64; 2] {
        self.limit_range_typed(limits, minpos, crate::numeric::Precision::F64)
            .limits
    }

    /// Apply domain limits while retaining the minpos scalar's arithmetic precision.
    pub fn limit_range_typed(
        self,
        mut limits: [f64; 2],
        minpos: f64,
        precision: crate::numeric::Precision,
    ) -> LimitedRange {
        let mut replaced = [false; 2];
        let mut minimum_defaulted = false;
        match self {
            Self::Separable(Scale::Log(_)) => {
                minimum_defaulted = !minpos.is_finite();
                let minimum = if minimum_defaulted { 1e-300 } else { minpos };
                for (index, value) in limits.iter_mut().enumerate() {
                    if *value <= 0. {
                        *value = minimum;
                        replaced[index] = true;
                    }
                }
            }
            Self::Logit => {
                minimum_defaulted = !minpos.is_finite();
                let minimum = if minimum_defaulted { 1e-7 } else { minpos };
                let precision = if minimum_defaulted {
                    crate::numeric::Precision::F64
                } else {
                    precision
                };
                if limits[0] <= 0. {
                    limits[0] = minimum;
                    replaced[0] = true;
                }
                if limits[1] >= 1. {
                    limits[1] = precision.round(1. - minimum);
                    replaced[1] = true;
                }
            }
            _ => {}
        }
        LimitedRange {
            limits,
            replaced,
            minimum_defaulted,
        }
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
