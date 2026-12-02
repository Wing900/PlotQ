//! Bivariate coordinate operations and index snapshots before live LUT declaration.
use super::{coordinates::Coordinate, lookup::Error};
use crate::{
    color::typed::{Buffer, Operation, Scalar, Storage, TypedError},
    numeric::diagnostics::{ErrorFlags, OperationEvent},
};

/// Multiply a masked coordinate by its strong integer factor, preserving masked data.
pub fn scale(axis: &mut Coordinate, bins: usize) -> Result<OperationEvent, TypedError> {
    if axis.mask.len() != axis.data.values.len() {
        return Err(TypedError::Shape);
    }
    let mut flags = ErrorFlags::NONE;
    if matches!(axis.data.storage, Storage::Float(_)) {
        for (value, mask) in axis.data.values.iter_mut().zip(&axis.mask) {
            let result = axis.data.storage.inplace_outcome(
                *value,
                Scalar::Integer(if *mask { 1 } else { bins as i128 }),
                Storage::Signed(64),
                Operation::Multiply,
            )?;
            *value = result.value;
            flags = flags.union(result.flags);
        }
    }
    Ok(OperationEvent {
        operation: "multiply",
        flags,
        ignored_flags: ErrorFlags::NONE,
    })
}

/// Equality treats a coordinate masked on only one side as unequal.
pub fn upper(axis: &mut Coordinate, bins: usize) -> Result<OperationEvent, TypedError> {
    if axis.mask.len() != axis.data.values.len() {
        return Err(TypedError::Shape);
    }
    let rhs = Scalar::Integer(bins as i128 - 1);
    let mut flags = ErrorFlags::NONE;
    let replacement = axis.data.storage.cast(rhs);
    for (value, mask) in axis.data.values.iter_mut().zip(&axis.mask) {
        if !mask && value.float() == bins as f64 {
            flags = flags.union(axis.data.storage.cast_flags(rhs));
            *value = replacement;
        }
    }
    Ok(OperationEvent {
        operation: "cast",
        flags,
        ignored_flags: ErrorFlags::NONE,
    })
}

/// Captured coordinate indices and independent bad/outside rows.
pub struct Selection {
    /// Shape of the coordinate declaration.
    pub shape: Vec<usize>,
    /// Platform integer indices, before checking actual LUT dimensions.
    pub indices: Vec<[i128; 2]>,
    /// Explicit bad mask or per-axis NaN inference.
    pub bad: Vec<bool>,
    /// Source out-of-domain classification.
    pub outside: Vec<bool>,
}
/// Capture index and mask results after coordinate scaling notifications.
pub fn select(
    first: &Coordinate,
    second: &Coordinate,
    bins: [usize; 2],
) -> Result<Selection, TypedError> {
    let count = first.data.values.len();
    if first.data.shape != second.data.shape
        || second.data.values.len() != count
        || first.mask.len() != count
        || second.mask.len() != count
    {
        return Err(TypedError::Shape);
    }
    let has_mask = [
        first.mask.iter().any(|v| *v),
        second.mask.iter().any(|v| *v),
    ];
    let mut result = Selection {
        shape: first.data.shape.clone(),
        indices: Vec::new(),
        bad: Vec::new(),
        outside: Vec::new(),
    };
    result
        .indices
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    result
        .bad
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    result
        .outside
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    for i in 0..count {
        let values = [first.data.values[i], second.data.values[i]];
        let masks = [first.mask[i], second.mask[i]];
        let mut outside = false;
        let mut bad = false;
        for axis in 0..2 {
            outside |= match values[axis] {
                Scalar::Integer(value) => value < 0 || value >= bins[axis] as i128,
                Scalar::Float(value) => value < 0. || value >= bins[axis] as f64,
            };
            bad |= if has_mask[axis] {
                masks[axis]
            } else {
                matches!(values[axis], Scalar::Float(v) if v.is_nan())
            };
        }
        result.indices.push(if outside || bad {
            [0, 0]
        } else {
            values.map(|v| Storage::Signed(64).cast(v).integer())
        });
        result.outside.push(outside);
        result.bad.push(bad);
    }
    Ok(result)
}
impl Selection {
    /// Advanced-index a newly declared LUT, checking its current physical dimensions.
    pub fn take(&self, lut: &Buffer) -> Result<Buffer, Error> {
        if lut.shape.len() != 3
            || lut.shape[2] != 4
            || lut.shape[0]
                .checked_mul(lut.shape[1])
                .and_then(|n| n.checked_mul(4))
                != Some(lut.values.len())
        {
            return Err(TypedError::Shape.into());
        }
        let mut values = Vec::new();
        values
            .try_reserve_exact(
                self.indices
                    .len()
                    .checked_mul(4)
                    .ok_or(TypedError::Capacity)?,
            )
            .map_err(|_| TypedError::Capacity)?;
        for indices in &self.indices {
            for (axis, &index) in indices.iter().enumerate() {
                let size = lut.shape[axis];
                if index < 0 || index >= size as i128 {
                    return Err(Error::Index { axis, index, size });
                }
            }
            let start = (indices[0] as usize * lut.shape[1] + indices[1] as usize) * 4;
            values.extend_from_slice(&lut.values[start..start + 4]);
        }
        let mut shape = self.shape.clone();
        shape.push(4);
        Ok(Buffer {
            storage: lut.storage,
            shape,
            values,
        })
    }
}
