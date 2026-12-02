//! Colorizer RGB/RGBA pass-through semantics, including dtype and channel masks.
use super::{ColorError, Precision, Sample};

/// Input channel encoding; byte input is converted to normalized float32.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RgbEncoding {
    /// Unsigned eight-bit RGB/RGBA channels.
    Bytes,
    /// Floating channel storage precision.
    Float(Precision),
}

/// Owned straight-alpha pixels and compatibility channel masks.
#[derive(Clone, Debug)]
pub struct RgbColors {
    /// One straight RGBA tuple per pixel.
    pub values: Vec<[f64; 4]>,
    /// Output masks retained by masked RGBA inputs.
    pub masks: Vec<[bool; 4]>,
    /// Floating precision of the public result.
    pub precision: Precision,
}

/// Convert an RGB/RGBA buffer without a normalization or colormap operation.
pub fn map_rgb(
    samples: &[Sample],
    channels: usize,
    encoding: RgbEncoding,
    alpha: &[f64],
    masked_array: bool,
) -> Result<RgbColors, ColorError> {
    map_rgb_options(
        samples,
        channels,
        encoding,
        alpha,
        masked_array,
        false,
        true,
    )
}

/// Standard Colorizer options: bytes controls output encoding; norm validates ranges.
pub fn map_rgb_options(
    samples: &[Sample],
    channels: usize,
    encoding: RgbEncoding,
    alpha: &[f64],
    masked_array: bool,
    bytes: bool,
    norm: bool,
) -> Result<RgbColors, ColorError> {
    if !matches!(channels, 3 | 4) || !samples.len().is_multiple_of(channels) {
        return Err(ColorError::RgbShape);
    }
    let count = samples.len() / channels;
    if count == 0 && norm && matches!(encoding, RgbEncoding::Float(_)) {
        return Err(ColorError::RgbShape);
    }
    if channels == 3 && !alpha.is_empty() && alpha.len() != 1 && alpha.len() != count {
        return Err(ColorError::AlphaShape);
    }
    let precision = match encoding {
        RgbEncoding::Bytes if channels == 4 && masked_array => Precision::F64,
        RgbEncoding::Bytes => Precision::F32,
        RgbEncoding::Float(p) => p,
    };
    let mut values = Vec::new();
    let mut masks = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| ColorError::Capacity)?;
    masks
        .try_reserve_exact(count)
        .map_err(|_| ColorError::Capacity)?;
    for (i, pixel) in samples.chunks_exact(channels).enumerate() {
        let mut rgba = [0.; 4];
        let mut mask = [false; 4];
        for c in 0..channels {
            rgba[c] = pixel[c].value;
            if channels == 4 {
                mask[c] = pixel[c].masked;
            }
        }
        if channels == 3 {
            let a = if alpha.is_empty() {
                1.
            } else {
                alpha[if alpha.len() == 1 { 0 } else { i }]
            };
            rgba[3] = match encoding {
                RgbEncoding::Float(p) => p.round(a),
                RgbEncoding::Bytes => {
                    if !(0. ..=1.).contains(&a) {
                        return Err(ColorError::RgbRange);
                    }
                    (a * 255.) as u8 as f64
                }
            };
        }
        if matches!(encoding, RgbEncoding::Float(_))
            && pixel
                .iter()
                .any(|value| !value.masked && value.value.is_nan())
        {
            rgba = [0.; 4];
            mask = [false; 4];
        }
        values.push(rgba);
        masks.push(mask);
    }
    if let RgbEncoding::Float(_) = encoding {
        // NumPy reductions propagate unmasked NaN. A masked RGB declaration
        // first becomes a plain RGB buffer; masked RGBA keeps its channel mask.
        let mut nan = false;
        let mut outside = false;
        for (pixel, mask) in values.iter().zip(&masks) {
            for c in 0..4 {
                if !mask[c] {
                    nan |= pixel[c].is_nan();
                    outside |= pixel[c] < 0. || pixel[c] > 1.;
                }
            }
        }
        if norm && outside && !nan {
            return Err(ColorError::RgbRange);
        }
        if bytes {
            let multiply_precision = if channels == 4 && masked_array {
                Precision::F64
            } else {
                precision
            };
            for (pixel, mask) in values.iter_mut().zip(&masks) {
                for (value, masked) in pixel.iter_mut().zip(mask) {
                    let scaled = if *masked {
                        *value
                    } else {
                        multiply_precision.round(*value * 255.)
                    };
                    *value = if scaled.is_finite() {
                        scaled.trunc().rem_euclid(256.)
                    } else {
                        0.
                    };
                }
            }
        }
    } else if !bytes {
        for (pixel, mask) in values.iter_mut().zip(&masks) {
            for (value, masked) in pixel.iter_mut().zip(mask) {
                if *masked {
                    continue;
                }
                *value = if precision == Precision::F64 {
                    *value / 255.
                } else {
                    f64::from(*value as f32 / 255.)
                };
            }
        }
    }
    for ((pixel, mask), source) in values
        .iter_mut()
        .zip(&mut masks)
        .zip(samples.chunks_exact(channels))
    {
        if source.iter().any(|value| value.masked) {
            pixel[3] = 0.;
            mask[3] = false;
        }
    }
    Ok(RgbColors {
        values,
        masks,
        precision,
    })
}
