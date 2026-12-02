//! Typed bivariate index selection and RGBA publication.
use super::coordinates::Coordinate;
use crate::color::typed::{Buffer, Operation, Scalar, Storage, TypedError};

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

fn scaled(axis: &Coordinate, bins: usize) -> Result<Vec<Scalar>, TypedError> {
    if axis.mask.len() != axis.data.values.len() {
        return Err(TypedError::Shape);
    }
    let storage = axis.data.storage;
    axis.data
        .values
        .iter()
        .zip(&axis.mask)
        .map(|(&v, &masked)| {
            if matches!(storage, Storage::Float(_)) {
                let result = if masked {
                    v
                } else {
                    storage.weak_integer(v, bins as i128, Operation::Multiply)?
                };
                Ok(if result.float() == bins as f64 {
                    storage.cast(Scalar::Integer(bins as i128 - 1))
                } else {
                    result
                })
            } else {
                Ok(v)
            }
        })
        .collect()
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
    let x = scaled(first, n)?;
    let y = scaled(second, m)?;
    let has_x_mask = first.mask.iter().any(|v| *v);
    let has_y_mask = second.mask.iter().any(|v| *v);
    let count = x.len();
    let mut values = Vec::new();
    values
        .try_reserve_exact(count.checked_mul(4).ok_or(TypedError::Capacity)?)
        .map_err(|_| TypedError::Capacity)?;
    let mut bad_rows = Vec::new();
    bad_rows
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    for i in 0..count {
        let beyond = |v: Scalar, bins: usize| match v {
            Scalar::Integer(v) => v < 0 || v >= bins as i128,
            Scalar::Float(v) => v < 0. || v >= bins as f64,
        };
        let out = beyond(x[i], n) || beyond(y[i], m);
        let bad_x = if has_x_mask {
            first.mask[i]
        } else {
            matches!(x[i],Scalar::Float(v) if v.is_nan())
        };
        let bad_y = if has_y_mask {
            second.mask[i]
        } else {
            matches!(y[i],Scalar::Float(v) if v.is_nan())
        };
        let invalid = bad_x || bad_y;
        let mut indices = [0usize; 2];
        for (axis, (value, size)) in [(x[i], n), (y[i], m)].into_iter().enumerate() {
            let index = if out || invalid {
                0
            } else {
                Storage::Signed(64).cast(value).integer()
            };
            if index < 0 || index >= size as i128 {
                return Err(Error::Index { axis, index, size });
            }
            indices[axis] = index as usize;
        }
        let start = (indices[0] * m + indices[1]) * 4;
        for channel in 0..4 {
            values.push(if invalid {
                lut.storage.cast(Scalar::Float(bad[channel]))
            } else if out {
                lut.storage.cast(Scalar::Float(outside[channel]))
            } else {
                lut.values[start + channel]
            });
        }
        bad_rows.push(invalid);
    }
    let mut shape = first.data.shape.clone();
    shape.push(4);
    Ok(Mapped {
        colors: Buffer {
            storage: lut.storage,
            values,
            shape,
        },
        bad: bad_rows,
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
