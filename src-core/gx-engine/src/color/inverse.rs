//! Inverse normalization queries use the same resolved declarations as colors.
use super::{ColorError, NormKind, Precision, ResolvedNorm, Sample};

impl ResolvedNorm {
    /// Invert a normalized sample. `scalar` retains the scalar affine dtype
    /// convention; array queries follow masked-array promotion rules.
    pub fn inverse(&self, sample: Sample, scalar: bool) -> Result<Sample, ColorError> {
        if self.spec.kind.scaled()
            && (!self
                .spec
                .kind
                .transform(self.vmin, Precision::F64)
                .is_finite()
                || !self
                    .spec
                    .kind
                    .transform(self.vmax, Precision::F64)
                    .is_finite())
        {
            return Err(ColorError::TransformBounds);
        }
        let Sample {
            mut value,
            mut masked,
            precision,
        } = sample;
        let output_precision = match self.spec.kind {
            NormKind::Identity => return Ok(sample),
            NormKind::Boundary { .. } => return Err(ColorError::NonInvertible),
            NormKind::Power { gamma } => {
                if gamma == 0. {
                    return Err(ColorError::ZeroDivision);
                }
                if value > 0. {
                    value = super::power::evaluate(value, 1. / gamma, precision).value;
                }
                value =
                    precision.round(precision.round(value * (self.vmax - self.vmin)) + self.vmin);
                precision
            }
            NormKind::TwoSlope { center } => {
                value = if value < 0. {
                    f64::NEG_INFINITY
                } else if value > 1. {
                    f64::INFINITY
                } else if value < 0.5 {
                    self.vmin + value * 2. * (center - self.vmin)
                } else {
                    center + (value - 0.5) * 2. * (self.vmax - center)
                };
                masked = false;
                Precision::F64
            }
            NormKind::Linear | NormKind::Centered { .. } => {
                let p = if scalar { precision } else { Precision::F64 };
                value = p.round(self.vmin + p.round(value * (self.vmax - self.vmin)));
                p
            }
            ref kind => {
                let lo = kind.transform(self.vmin, Precision::F64);
                let hi = kind.transform(self.vmax, Precision::F64);
                value = value * (hi - lo) + lo;
                return kind.inverse_transformed(Sample {
                    value,
                    masked,
                    precision: Precision::F64,
                });
            }
        };
        Ok(Sample {
            value,
            masked,
            precision: output_precision,
        })
    }
}
