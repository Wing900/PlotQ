//! Dtype-aware scale stages shared by normalization and standard transform queries.
use super::{ColorError, NormKind, Precision, Sample};
use crate::solve::scale::builtin::BuiltinTransform;

impl NormKind {
    /// Evaluate a batch, retaining the symmetric-log all-linear dtype fast path.
    pub fn transformed_batch(
        &self,
        samples: &[Sample],
        inverse: bool,
        masked_input: bool,
    ) -> Result<Vec<Sample>, ColorError> {
        self.transformed_batch_with_boundary(samples, inverse, masked_input, None)
    }

    /// Evaluate with a callback-provided inverse symmetric-log linear boundary.
    pub fn transformed_batch_with_boundary(
        &self,
        samples: &[Sample],
        inverse: bool,
        masked_input: bool,
        linear_boundary: Option<f64>,
    ) -> Result<Vec<Sample>, ColorError> {
        let linear = if let Self::SymLog {
            base,
            threshold,
            scale,
        } = *self
        {
            let adjusted = scale / (1. - 1. / base);
            let boundary = if inverse {
                linear_boundary.unwrap_or(threshold * adjusted)
            } else {
                threshold
            };
            Some((
                adjusted,
                boundary,
                samples.iter().all(|s| s.value.abs() <= boundary),
            ))
        } else {
            None
        };
        samples
            .iter()
            .map(|&sample| {
                let mut output = if inverse
                    && linear_boundary.is_some()
                    && let Self::SymLog {
                        base,
                        threshold,
                        scale,
                    } = *self
                {
                    let value = BuiltinTransform::SymLog {
                        base,
                        threshold,
                        linear_scale: scale,
                    }
                    .inverse_data_with_linear_boundary(sample.value, linear_boundary)
                    .map_err(|_| ColorError::NonInvertible)?;
                    Sample {
                        value,
                        precision: Precision::F64,
                        masked: sample.masked || (masked_input && !value.is_finite()),
                    }
                } else {
                    self.transformed(sample, inverse, masked_input)?
                };
                if !masked_input && let Some((adjusted, boundary, all_inside)) = linear {
                    let p = sample.precision;
                    if sample.value.abs() <= boundary {
                        output.value = if inverse {
                            p.round(sample.value / p.round(adjusted))
                        } else {
                            p.round(sample.value * p.round(adjusted))
                        };
                    }
                    if all_inside {
                        output.precision = p;
                    }
                }
                Ok(output)
            })
            .collect()
    }

    /// Apply a declared transform with ndarray versus masked-array dtype semantics.
    pub fn transformed(
        &self,
        sample: Sample,
        inverse: bool,
        masked_input: bool,
    ) -> Result<Sample, ColorError> {
        let p = sample.precision;
        if !masked_input {
            match *self {
                Self::Asinh { width } => {
                    let x = p.round(sample.value / p.round(width));
                    let y = if inverse { x.sinh() } else { x.asinh() };
                    return Ok(Sample {
                        value: p.round(p.round(width) * p.round(y)),
                        ..sample
                    });
                }
                Self::Logit {
                    nonpositive_clip, ..
                } => {
                    let x = sample.value;
                    let value = if inverse {
                        p.round(1. / p.round(1. + p.round(10_f64.powf(-x))))
                    } else if nonpositive_clip && x <= 0. {
                        -1000.
                    } else if nonpositive_clip && x >= 1. {
                        1000.
                    } else {
                        p.round(p.round(x / p.round(1. - x)).log10())
                    };
                    return Ok(Sample { value, ..sample });
                }
                _ => {}
            }
        }
        let mut output = if inverse {
            self.inverse_transformed(sample)?
        } else {
            self.forward_transformed(sample)
        };
        if inverse {
            if let Self::LogBase { base, .. } = *self {
                output.precision = if base == 2. || base == std::f64::consts::E {
                    p
                } else {
                    Precision::F64
                };
                output.value = output.precision.round(output.value);
            } else if matches!(
                self,
                Self::Asinh { .. } | Self::SymLog { .. } | Self::Logit { .. }
            ) {
                output.precision = Precision::F64;
            }
        }
        if !masked_input {
            output.masked = sample.masked;
            if !sample.value.is_finite() {
                output.value = if inverse {
                    sample.value
                } else {
                    self.transform(sample.value, p)
                };
            }
        }
        Ok(output)
    }

    /// Apply the inverse scale stage without a normalization affine step.
    pub fn inverse_transformed(&self, sample: Sample) -> Result<Sample, ColorError> {
        let Sample {
            mut value,
            mut masked,
            precision,
        } = sample;
        let transformed = match *self {
            NormKind::Log => {
                value = 10_f64.powf(value);
                None
            }
            NormKind::LogBase { base, .. } => {
                value = base.powf(value);
                None
            }
            NormKind::Logit { .. } => {
                value = 1. / (1. + 10_f64.powf(-value));
                masked |= !value.is_finite();
                None
            }
            NormKind::ScaledIdentity => None,
            NormKind::SymLog {
                base,
                threshold,
                scale,
            } => Some(
                BuiltinTransform::SymLog {
                    base,
                    threshold,
                    linear_scale: scale,
                }
                .inverse(value),
            ),
            NormKind::Asinh { width } => Some(BuiltinTransform::Asinh { width }.inverse(value)),
            _ => return Err(ColorError::NonInvertible),
        };
        if let Some(result) = transformed {
            match result {
                Ok(result) => value = result,
                Err(_) => {
                    value = f64::NAN;
                    masked = true;
                }
            }
        }
        Ok(Sample {
            value,
            masked,
            precision,
        })
    }

    /// Apply the masked-array scale stage used by generated normalization.
    pub fn forward_transformed(&self, sample: Sample) -> Sample {
        let mut value = self.transform(sample.value, sample.precision);
        let mut masked = sample.masked;
        match self {
            Self::Log
            | Self::LogBase {
                masked_input: true, ..
            } if sample.value <= 0. => {
                masked = true;
                value = if matches!(
                    self,
                    Self::LogBase {
                        nonpositive_clip: true,
                        ..
                    }
                ) {
                    -1000.
                } else {
                    1.
                };
            }
            Self::Logit {
                masked_input: true,
                nonpositive_clip,
            } if !(0. ..1.).contains(&sample.value) || sample.value == 0. => {
                masked = true;
                value = if *nonpositive_clip && sample.value <= 0. {
                    -1000.
                } else if *nonpositive_clip && sample.value >= 1. {
                    1000.
                } else {
                    1.
                };
            }
            Self::SymLog { threshold, .. } if !value.is_finite() => {
                masked = true;
                value = sample.value.signum() * threshold;
            }
            Self::Asinh { .. } if !value.is_finite() => {
                masked = true;
                value = 1.;
            }
            _ => {}
        }
        Sample {
            value,
            masked,
            precision: self.transformed_precision(sample.precision),
        }
    }
}
