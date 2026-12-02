use super::{ColorError, Lookup};

pub use crate::numeric::Precision;

#[derive(Clone, Copy, Debug, PartialEq)]
/// One normalized source value with independent invalid-data metadata.
pub struct Sample {
    /// Numeric value, represented losslessly for either floating precision.
    pub value: f64,
    /// Explicit input mask, independent of NaN and infinity.
    pub masked: bool,
    /// Precision used for NumPy-compatible intermediate rounding.
    pub precision: Precision,
}

#[derive(Clone, Debug, PartialEq)]
/// Declarative built-in normalization algorithms. User callbacks remain external.
pub enum NormKind {
    /// Affine Normalize.
    Linear,
    /// Symmetric affine normalization around a center.
    Centered {
        /// Center of the automatic symmetric limits.
        center: f64,
    },
    /// Two affine slopes meeting at normalized 0.5.
    TwoSlope {
        /// Data value mapped to 0.5.
        center: f64,
    },
    /// Positive normalized values raised to a power.
    Power {
        /// Exponent, applied only above normalized zero.
        gamma: f64,
    },
    /// Base-10 logarithmic normalization, masking nonpositive data.
    Log,
    /// A scale-derived logarithm with explicit nonpositive clipping policy.
    LogBase {
        /// Logarithm base.
        base: f64,
        /// Match the scale's finite -1000 sentinel for nonpositive inputs.
        nonpositive_clip: bool,
        /// Masked-array ufuncs preserve domain masks even when clip assigns a sentinel.
        masked_input: bool,
    },
    /// Log-odds normalization derived from a LogitScale.
    Logit {
        /// Replace out-of-domain values by finite +/-1000 sentinels.
        nonpositive_clip: bool,
        /// Masked-array ufuncs preserve domain masks even when clip assigns a sentinel.
        masked_input: bool,
    },
    /// Identity transform with ScaleNorm finite-domain filtering semantics.
    ScaledIdentity,
    /// Symmetric logarithmic transform with a linear central region.
    SymLog {
        /// Logarithm base.
        base: f64,
        /// Half-width of the linear region.
        threshold: f64,
        /// Relative visual extent of the linear region.
        scale: f64,
    },
    /// Smooth inverse-hyperbolic-sine transform.
    Asinh {
        /// Linear width parameter.
        width: f64,
    },
    /// Half-open discrete intervals producing signed int16 indices.
    Boundary {
        /// Ordered interval edges.
        edges: Vec<f64>,
        /// Colormap stop count.
        colors: usize,
        /// Region count including requested extensions.
        regions: usize,
        /// One when a lower extension occupies the first region.
        offset: usize,
    },
    /// Floating NoNorm inputs remain normalized coordinates. Integer NoNorm
    /// inputs enter ColorLut directly as Lookup::Index, without f64 conversion.
    Identity,
}

#[derive(Clone, Debug, PartialEq)]
/// Raw normalization declaration, retaining unresolved automatic bounds.
pub struct NormSpec {
    /// Built-in algorithm and its parameters.
    pub kind: NormKind,
    /// Optional explicit lower bound.
    pub vmin: Option<f64>,
    /// Optional explicit upper bound.
    pub vmax: Option<f64>,
    /// Clamp data to the bounds before applying the transform.
    pub clip: bool,
}

#[derive(Clone, Debug, PartialEq)]
/// Normalization declaration with automatic limits resolved against a buffer.
pub struct ResolvedNorm {
    /// Original declaration for revision tracking.
    pub spec: NormSpec,
    /// Resolved lower bound.
    pub vmin: f64,
    /// Resolved upper bound.
    pub vmax: f64,
    /// Limits to publish to the facade; empty affine inputs can retain None.
    pub limits: (Option<f64>, Option<f64>),
}

impl NormKind {
    pub(super) fn transform(&self, x: f64, p: Precision) -> f64 {
        match *self {
            Self::Log => p.round(x.log10()),
            Self::LogBase {
                base,
                nonpositive_clip,
                masked_input,
            } => {
                if masked_input && x <= 0. {
                    f64::NAN
                } else if nonpositive_clip && x <= 0. {
                    -1000.
                } else if base == 10. {
                    p.round(x.log10())
                } else if base == 2. {
                    p.round(x.log2())
                } else if base == std::f64::consts::E {
                    p.round(x.ln())
                } else {
                    p.round(x.ln()) / base.ln()
                }
            }
            Self::Logit {
                nonpositive_clip,
                masked_input,
            } => {
                if masked_input && (!(0. ..1.).contains(&x) || x == 0.) {
                    f64::NAN
                } else if nonpositive_clip && x <= 0. {
                    -1000.
                } else if nonpositive_clip && x >= 1. {
                    1000.
                } else {
                    (x / (1. - x)).log10()
                }
            }
            Self::Asinh { width } => (x / width).asinh() * width,
            Self::SymLog {
                base,
                threshold,
                scale,
            } => {
                let adjusted = scale / (1. - 1. / base);
                if x.abs() <= threshold {
                    x * adjusted
                } else {
                    let term =
                        adjusted - threshold.ln() / base.ln() + p.round(x.abs().ln()) / base.ln();
                    p.round(x.signum() * threshold) * term
                }
            }
            _ => x,
        }
    }
    pub(super) fn transformed_precision(&self, source: Precision) -> Precision {
        if matches!(
            self,
            Self::SymLog { .. } | Self::Asinh { .. } | Self::Logit { .. }
        ) || matches!(self, Self::LogBase { base, .. } if *base != 2. && *base != 10. && *base != std::f64::consts::E)
        {
            Precision::F64
        } else {
            source
        }
    }

    pub(super) fn scaled(&self) -> bool {
        matches!(
            self,
            Self::Log
                | Self::LogBase { .. }
                | Self::Logit { .. }
                | Self::ScaledIdentity
                | Self::Asinh { .. }
                | Self::SymLog { .. }
        )
    }
}

impl NormSpec {
    /// Resolve automatic limits in one traversal. Masked samples are excluded;
    /// plain NaN is retained for linear norms, matching masked-array reduction.
    pub fn resolve_bounds(&self, samples: &[Sample]) -> (Option<f64>, Option<f64>) {
        if matches!(self.kind, NormKind::Identity | NormKind::Boundary { .. }) {
            return (self.vmin, self.vmax);
        }
        if samples.is_empty() && !self.kind.scaled() {
            return (self.vmin, self.vmax);
        }
        let mut low: Option<f64> = None;
        let mut high: Option<f64> = None;
        for sample in samples {
            if sample.masked
                || (self.kind.scaled()
                    && !self
                        .kind
                        .transform(sample.value, sample.precision)
                        .is_finite())
            {
                continue;
            }
            let value = sample.value;
            low = Some(match low {
                None => value,
                Some(old) if old.is_nan() || value.is_nan() => f64::NAN,
                Some(old) => old.min(value),
            });
            high = Some(match high {
                None => value,
                Some(old) if old.is_nan() || value.is_nan() => f64::NAN,
                Some(old) => old.max(value),
            });
        }
        let mut vmin = self.vmin.or(low).unwrap_or(0.);
        let mut vmax = self.vmax.or(high).unwrap_or(0.);
        match self.kind {
            NormKind::Centered { center } if self.vmin.is_none() || self.vmax.is_none() => {
                if let (Some(low), Some(high)) = (low, high) {
                    let half = if low.is_nan() || high.is_nan() {
                        f64::NAN
                    } else {
                        (center - low).max(high - center)
                    };
                    vmin = center - half;
                    vmax = center + half;
                } else {
                    // A fully masked halfrange is converted to zero by each
                    // extrema setter; the final vmax setter mirrors vmin.
                    vmin = 2. * center;
                    vmax = 0.;
                }
            }
            NormKind::TwoSlope { center } => {
                if vmin >= center {
                    vmin = center - (vmax - center);
                }
                if vmax <= center {
                    vmax = center + (center - vmin);
                }
            }
            _ => {}
        }
        (Some(vmin), Some(vmax))
    }

    /// Resolve limits and validate the numerical operation. The facade can
    /// publish resolve_bounds first, allowing callbacks to update declarations.
    pub fn resolve(&self, samples: &[Sample]) -> Result<ResolvedNorm, ColorError> {
        let limits = self.resolve_bounds(samples);
        if (limits.0.is_none() || limits.1.is_none())
            && matches!(
                self.kind,
                NormKind::Power { .. } | NormKind::TwoSlope { .. }
            )
        {
            return Err(ColorError::Unscaled);
        }
        let (vmin, vmax) = (limits.0.unwrap_or(0.), limits.1.unwrap_or(0.));
        match self.kind {
            NormKind::TwoSlope { center } if !(vmin <= center && center <= vmax) => {
                return Err(ColorError::Bounds);
            }
            NormKind::Boundary {
                ref edges,
                colors,
                regions,
                ..
            } if edges.len() < 2
                || colors < regions
                || regions == 0
                || (edges.windows(2).any(|w| w[0] > w[1])
                    && edges.windows(2).any(|w| w[0] < w[1])) =>
            {
                return Err(ColorError::Boundaries);
            }
            _ => {}
        }
        if vmin > vmax && !matches!(self.kind, NormKind::Boundary { .. } | NormKind::Identity) {
            return Err(ColorError::Bounds);
        }
        if self.kind.scaled()
            && vmin != vmax
            && (!self.kind.transform(vmin, Precision::F64).is_finite()
                || !self.kind.transform(vmax, Precision::F64).is_finite())
        {
            return Err(ColorError::TransformBounds);
        }
        Ok(ResolvedNorm {
            spec: self.clone(),
            vmin,
            vmax,
            limits,
        })
    }
}

impl ResolvedNorm {
    /// Normalize one value, retaining integer-vs-floating lookup semantics.
    pub fn map(&self, sample: Sample) -> Lookup {
        let Sample {
            mut value,
            mut masked,
            precision: p,
        } = sample;
        let kind = &self.spec.kind;
        if matches!(kind, NormKind::Identity) {
            return Lookup::Normalized(sample);
        }
        if let NormKind::Boundary {
            edges,
            colors,
            regions,
            offset,
        } = kind
        {
            if self.spec.clip {
                value = p.round(clip(value, self.vmin, self.vmax));
            }
            let descending = edges[0] > edges[edges.len() - 1];
            let bin = (if descending {
                edges.partition_point(|edge| *edge > value)
            } else if value.is_nan() {
                edges.len()
            } else {
                edges.partition_point(|edge| *edge <= value)
            }) as i128
                - 1
                + *offset as i128;
            let mapped = if colors > regions {
                if *regions == 1 && bin == 0 {
                    ((colors - 1) / 2) as f64
                } else if *regions > 1 {
                    (colors - 1) as f64 / (regions - 1) as f64 * bin as f64
                } else {
                    bin as f64
                }
            } else {
                bin as f64
            };
            let mut index = (mapped as i128) as i16;
            if value < self.vmin {
                index = -1;
            }
            if value >= self.vmax {
                index = (colors - usize::from(self.spec.clip)) as i16;
            }
            return Lookup::Index {
                value: i128::from(index),
                masked,
            };
        }
        let output_precision;
        if let NormKind::TwoSlope { center } = *kind {
            value = if value < self.vmin {
                f64::NEG_INFINITY
            } else if value > self.vmax {
                f64::INFINITY
            } else if value < center {
                (value - self.vmin) / (center - self.vmin) * 0.5
            } else if value == self.vmax {
                1.
            } else {
                0.5 + (value - center) / (self.vmax - center) * 0.5
            };
            output_precision = Precision::F64;
        } else if self.vmin == self.vmax {
            value = 0.;
            output_precision = p;
        } else {
            if self.spec.clip {
                value = p.round(clip(value, self.vmin, self.vmax));
            }
            let (lo, hi) = if kind.scaled() {
                value = kind.transform(value, p);
                (
                    kind.transform(self.vmin, Precision::F64),
                    kind.transform(self.vmax, Precision::F64),
                )
            } else {
                (self.vmin, self.vmax)
            };
            let result_precision = kind.transformed_precision(p);
            value = affine_sample(
                Sample {
                    value,
                    masked,
                    precision: result_precision,
                },
                lo,
                hi,
                false,
                false,
            )
            .value;
            if let NormKind::Power { gamma } = *kind
                && value > 0.
            {
                value = super::power::evaluate(value, gamma, p).value;
            }
            if kind.scaled() {
                masked |= !value.is_finite();
            }
            output_precision = result_precision;
        }
        Lookup::Normalized(Sample {
            value,
            masked,
            precision: output_precision,
        })
    }
}

fn clip(value: f64, low: f64, high: f64) -> f64 {
    if value.is_nan() || low.is_nan() || high.is_nan() {
        f64::NAN
    } else {
        value.max(low).min(high)
    }
}

/// Affine transformed-coordinate stage, including reversed and zero-width domains.
/// Degenerate raw-domain behavior is handled by the owning normalization first.
pub fn affine_sample(
    mut sample: Sample,
    low: f64,
    high: f64,
    inverse: bool,
    mask_invalid: bool,
) -> Sample {
    use super::affine::assignment;
    use crate::numeric::diagnostics::BinaryOperation;
    let p = sample.precision;
    let span = assignment(
        BinaryOperation::Subtract,
        Precision::F64,
        Precision::F64,
        high,
        low,
    )
    .value;
    sample.value = if inverse {
        let product = assignment(
            BinaryOperation::Multiply,
            Precision::F64,
            p,
            sample.value,
            span,
        )
        .value;
        assignment(BinaryOperation::Add, Precision::F64, p, low, product).value
    } else {
        let offset = assignment(
            BinaryOperation::Subtract,
            Precision::F64,
            p,
            sample.value,
            low,
        )
        .value;
        assignment(BinaryOperation::Divide, Precision::F64, p, offset, span).value
    };
    if mask_invalid {
        sample.masked |= !sample.value.is_finite();
    }
    sample
}
