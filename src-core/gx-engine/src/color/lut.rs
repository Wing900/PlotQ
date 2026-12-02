use super::{ColorError, Precision, Sample, indexing, typed::Scalar};
use crate::numeric::diagnostics::{self, BinaryOperation};

/// Float normalization and direct integer indexing have different LUT semantics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lookup {
    /// Normalized floating-point value with dtype and mask retained.
    Normalized(Sample),
    /// Direct integer lookup, used by NoNorm and BoundaryNorm.
    Index {
        /// Signed index; i128 also holds every unsigned 64-bit source value.
        value: i128,
        /// An explicitly masked value selects the bad row.
        masked: bool,
    },
}

/// Straight RGBA rows followed by under, over and bad rows. No image-specific
/// texture-height restriction is imposed on the shared CPU representation.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorLut {
    rows: Vec<[f64; 4]>,
    bins: usize,
}

impl ColorLut {
    /// Validate and retain the color-stop and sentinel rows.
    pub fn new(rows: Vec<[f64; 4]>) -> Result<Self, ColorError> {
        let bins = rows.len().checked_sub(3).ok_or(ColorError::LutShape)?;
        Ok(Self { rows, bins })
    }

    /// Borrow all rows, including the three sentinels.
    pub fn rows(&self) -> &[[f64; 4]] {
        &self.rows
    }
    /// Number of regular color stops.
    pub fn bins(&self) -> usize {
        self.bins
    }

    fn scaled(&self, sample: Sample) -> f64 {
        diagnostics::binary(
            BinaryOperation::Multiply,
            sample.precision,
            sample.value,
            sample.precision.round(self.bins as f64),
        )
        .value
    }
    fn invalid_float(&self, sample: Sample) -> bool {
        self.scaled(sample).is_nan()
    }

    /// Resolve one sample through the same typed index selector as standard queries.
    pub fn index(&self, lookup: Lookup) -> usize {
        let sentinels = [
            self.bins as i128,
            self.bins as i128 + 1,
            self.bins as i128 + 2,
        ];
        let (value, masked, over) = match lookup {
            Lookup::Index { value, masked } => (
                Scalar::Integer(value),
                masked,
                Scalar::Integer(self.bins as i128),
            ),
            Lookup::Normalized(sample) => {
                let threshold = sample.precision.round(self.bins as f64);
                let mut value = self.scaled(sample);
                if value == threshold {
                    value = sample.precision.round(self.bins as f64 - 1.);
                }
                (
                    Scalar::Float(value),
                    sample.masked,
                    Scalar::Float(threshold),
                )
            }
        };
        indexing::resolve(value, masked, true, over, sentinels).0 as usize
    }

    /// Return straight RGBA, applying optional clipped alpha and bad-row rules.
    pub fn color(&self, lookup: Lookup, alpha: Option<f64>) -> [f64; 4] {
        let index = self.index(lookup);
        let mut color = self.rows[index];
        if let Some(alpha) = alpha {
            color[3] = alpha.clamp(0., 1.);
            if index == self.bins + 2 && self.rows[index] == [0.; 4] {
                color = [0.; 4];
            }
        }
        color
    }

    /// Matplotlib bytes=True truncates; this is distinct from renderer RGBA rounding.
    pub fn bytes(&self, lookup: Lookup, alpha: Option<f64>) -> [u8; 4] {
        let index = self.index(lookup);
        let mut color = self.rows[index].map(|channel| super::typed::byte_cast(channel * 255.));
        let transparent_bad = index == self.bins + 2 && color == [0; 4];
        if let Some(alpha) = alpha {
            color[3] = super::typed::byte_cast(alpha.clamp(0., 1.) * 255.);
            if transparent_bad {
                color = [0; 4];
            }
        }
        color
    }

    /// Map a batch with absent, scalar or one-alpha-per-sample opacity.
    pub fn map(&self, samples: &[Lookup], alpha: &[f64]) -> Result<Vec<[f64; 4]>, ColorError> {
        if !alpha.is_empty() && alpha.len() != 1 && alpha.len() != samples.len() {
            return Err(ColorError::AlphaShape);
        }
        self.map_with(samples, alpha, |sample, a| self.color(sample, a))
    }

    /// Map a batch after quantizing the LUT, including transparent bad-row rules.
    pub fn map_bytes(&self, samples: &[Lookup], alpha: &[f64]) -> Result<Vec<[u8; 4]>, ColorError> {
        self.map_with(samples, alpha, |sample, a| self.bytes(sample, a))
    }

    /// Explicit masks take precedence over inferred NaN masks for the whole batch.
    pub fn bad_mask(&self, samples: &[Lookup]) -> Vec<bool> {
        let explicit = samples.iter().any(|v| match v {
            Lookup::Normalized(v) => v.masked,
            Lookup::Index { masked, .. } => *masked,
        });
        samples
            .iter()
            .map(|v| match v {
                Lookup::Normalized(v) => v.masked || (!explicit && self.invalid_float(*v)),
                Lookup::Index { masked, .. } => *masked,
            })
            .collect()
    }

    fn map_with<T>(
        &self,
        samples: &[Lookup],
        alpha: &[f64],
        color: impl Fn(Lookup, Option<f64>) -> T,
    ) -> Result<Vec<T>, ColorError> {
        if !alpha.is_empty() && alpha.len() != 1 && alpha.len() != samples.len() {
            return Err(ColorError::AlphaShape);
        }
        // With an explicit nonempty mask, Colormap does not infer a NaN mask.
        // Unmasked NaN casts to the minimum integer and take(mode="clip")
        // resolves it to row zero.
        let has_mask = samples.iter().any(|sample| match sample {
            Lookup::Normalized(sample) => sample.masked,
            Lookup::Index { masked, .. } => *masked,
        });
        let mut colors = Vec::new();
        colors
            .try_reserve_exact(samples.len())
            .map_err(|_| ColorError::Capacity)?;
        for (i, &sample) in samples.iter().enumerate() {
            let sample = match sample {
                Lookup::Normalized(value)
                    if has_mask && !value.masked && self.invalid_float(value) =>
                {
                    Lookup::Normalized(Sample {
                        value: 0.,
                        masked: false,
                        precision: Precision::F64,
                    })
                }
                sample => sample,
            };
            let a = if alpha.is_empty() {
                None
            } else {
                Some(alpha[if alpha.len() == 1 { 0 } else { i }])
            };
            colors.push(color(sample, a));
        }
        Ok(colors)
    }
}

impl From<f64> for Lookup {
    fn from(value: f64) -> Self {
        Self::Normalized(Sample {
            value,
            masked: false,
            precision: Precision::F64,
        })
    }
}
