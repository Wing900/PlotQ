//! Typed bivariate index selection and RGBA publication.
use super::{coordinates::Coordinate, indexing};
use crate::color::typed::{Buffer, Scalar, Storage, TypedError};

/// Coordinate indexing failures retain axis metadata for Python IndexError.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// Shared typed-array validation or conversion failure.
    Typed(TypedError),
    /// Index outside a lookup-table dimension.
    Index {
        /// Lookup axis.
        axis: usize,
        /// Signed platform index.
        index: i128,
        /// Lookup dimension size.
        size: usize,
    },
}
impl From<TypedError> for Error {
    fn from(value: TypedError) -> Self {
        Self::Typed(value)
    }
}

/// RGBA result plus bad rows retained for the later alpha assignment stage.
pub struct Mapped {
    /// Newly allocated typed output.
    pub colors: Buffer,
    /// Combined bad mask before casting coordinate indices.
    pub bad: Vec<bool>,
}

/// Lookup already broadcast coordinates without reducing their declared precision.
pub fn map(
    lut: &Buffer,
    first: &Coordinate,
    second: &Coordinate,
    bad: [f64; 4],
    outside: [f64; 4],
) -> Result<Mapped, Error> {
    if lut.shape.len() != 3
        || lut.shape[2] != 4
        || first.data.shape != second.data.shape
        || first.data.values.len() != second.data.values.len()
    {
        return Err(TypedError::Shape.into());
    }
    let (n, m) = (lut.shape[0], lut.shape[1]);
    if n.checked_mul(m).and_then(|v| v.checked_mul(4)) != Some(lut.values.len()) {
        return Err(TypedError::Shape.into());
    }
    let mut first = first.clone();
    let mut second = second.clone();
    for (axis, bins) in [(&mut first, n), (&mut second, m)] {
        if matches!(axis.data.storage, Storage::Float(_)) {
            indexing::scale(axis, bins)?;
            indexing::upper(axis, bins)?;
        }
    }
    let selected = indexing::select(&first, &second, [n, m])?;
    let mut colors = selected.take(lut)?;
    for (mask, rgba) in [(&selected.outside, outside), (&selected.bad, bad)] {
        crate::color::array::assign_rows(
            &mut colors,
            mask,
            &Buffer {
                storage: Storage::Float(crate::numeric::Precision::F64),
                shape: vec![4],
                values: rgba.into_iter().map(Scalar::Float).collect(),
            },
        )?;
    }
    Ok(Mapped {
        colors,
        bad: selected.bad,
    })
}

impl Mapped {
    /// Assign clipped opacity after optional byte conversion; transparent bad rows stay clear.
    pub fn opacity(
        &mut self,
        alpha: &Buffer,
        bytes: bool,
        transparent_bad: bool,
    ) -> Result<(), TypedError> {
        let count = self.bad.len();
        if alpha.values.len() != 1 && alpha.values.len() != count {
            return Err(TypedError::Shape);
        }
        for (i, pixel) in self
            .colors
            .values
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let value = alpha.values[if alpha.values.len() == 1 { 0 } else { i }];
            let value = alpha.storage.clip_unit(value);
            pixel[3] = self.colors.storage.cast(if bytes {
                Scalar::Integer(i128::from(alpha.storage.byte(value)?))
            } else {
                value
            });
            if transparent_bad && self.bad[i] {
                pixel.fill(self.colors.storage.cast(Scalar::Integer(0)));
            }
        }
        // Weak scalar conversion is checked even for empty ndarray operations.
        if bytes {
            alpha.storage.byte(Scalar::Integer(0))?;
        }
        Ok(())
    }
}
