//! Device-independent scalar normalization and straight-alpha colormap lookup.
//!
//! Numeric dtype, the mask and integer colormap indices are independent inputs.
//! Renderers convert these straight colors to their target encoding afterwards.
pub mod affine;
pub mod masked;
pub mod array;
pub mod bivariate;
pub mod composition;
pub mod indexing;
mod inverse;
mod lut;
mod norm;
#[cfg(test)]
mod norm_query_reference;
pub mod rgb;
pub mod power;
#[cfg(test)]
mod rgb_reference;
pub mod table;
#[cfg(test)]
mod table_reference;
#[cfg(test)]
mod tests;
mod transform;
pub mod typed;
#[cfg(test)]
mod typed_reference;

/// IEEE binary16 storage shared with the NumPy bridge.
pub use crate::numeric::Float16;
pub use lut::{ColorLut, Lookup};
pub use norm::{NormKind, NormSpec, Precision, ResolvedNorm, Sample, affine_sample};

#[derive(Clone, Debug, PartialEq)]
/// Validation or allocation failure before publishing a mapped color buffer.
pub enum ColorError {
    /// The requested normalization has no inverse.
    NonInvertible,
    /// Inverse normalization requires previously resolved limits.
    MissingLimits,
    /// A reciprocal exponent has a zero denominator.
    ZeroDivision,
    /// RGB input has an invalid channel count or incomplete pixel.
    RgbShape,
    /// Floating RGB channels or supplied alpha exceed their accepted range.
    RgbRange,
    /// An empty input left required automatic limits unresolved.
    Unscaled,
    /// Limits are in descending order or do not straddle the requested center.
    Bounds,
    /// A limit is outside the finite domain of the selected transform.
    TransformBounds,
    /// Boundary count, order or color-region allocation is invalid.
    Boundaries,
    /// The LUT lacks color stops or sentinel rows.
    LutShape,
    /// Mask length differs from data length.
    MaskShape,
    /// Alpha is neither absent, scalar nor matched to the data length.
    AlphaShape,
    /// The allocator cannot reserve the requested output storage.
    Capacity,
}

impl std::fmt::Display for ColorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "scalar color mapping: {self:?}")
    }
}
impl std::error::Error for ColorError {}
