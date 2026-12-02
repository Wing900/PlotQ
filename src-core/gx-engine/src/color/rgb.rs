//! Colorizer RGB/RGBA pass-through semantics, including dtype and channel masks.
pub mod alpha;
pub mod stages;
use super::{
    ColorError, Precision, Sample,
    typed::{Buffer, Scalar, Storage},
};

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
    let mut state = stages::RgbStages::new(samples, channels, encoding, masked_array, vec![count])?;
    if channels == 3 {
        let alpha = if alpha.is_empty() {
            vec![1.]
        } else {
            alpha.to_vec()
        };
        let (storage, values) = match encoding {
            RgbEncoding::Float(_) => (
                Storage::Float(Precision::F64),
                alpha.iter().map(|v| Scalar::Float(*v)).collect(),
            ),
            RgbEncoding::Bytes => {
                if alpha.iter().any(|v| !(0. ..=1.).contains(v)) {
                    return Err(ColorError::RgbRange);
                }
                (
                    Storage::Unsigned(8),
                    alpha
                        .iter()
                        .map(|v| Scalar::Integer(i128::from(super::typed::byte_cast(v * 255.))))
                        .collect(),
                )
            }
        };
        let shape = if alpha.len() == 1 {
            vec![]
        } else {
            vec![alpha.len()]
        };
        state
            .assign_alpha(&Buffer {
                storage,
                values,
                shape,
            })
            .map_err(|_| ColorError::AlphaShape)?;
    }
    state.clear_nan(samples)?;
    state.validate(norm)?;
    if matches!(encoding, RgbEncoding::Float(_)) && bytes {
        state.multiply_bytes();
        state.restore_multiply(None)?;
        state.cast_bytes();
    } else if matches!(encoding, RgbEncoding::Bytes) && !bytes {
        state.normalize_bytes();
    }
    state.source_masks(&samples.iter().map(|v| v.masked).collect::<Vec<_>>())?;
    Ok(state.colors)
}
