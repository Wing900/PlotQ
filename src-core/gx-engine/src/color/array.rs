//! Reusable staged operations on owned real color arrays.
pub mod operations;
pub mod values;
use super::{
    indexing::Indices,
    typed::{Buffer, Operation, Scalar, Storage, TypedError},
};
use crate::numeric::diagnostics::{ErrorFlags, OperationEvent};
fn event(operation: &'static str, flags: ErrorFlags) -> OperationEvent {
    OperationEvent {
        operation,
        flags,
        ignored_flags: ErrorFlags::NONE,
    }
}

/// Copy-style clipping, with NumPy's bool-to-int64 promotion for Python 0/1 bounds.
pub fn clip(values: &mut Buffer) {
    for value in &mut values.values {
        *value = values.storage.clip_unit(*value);
    }
    if values.storage == Storage::Bool {
        values.storage = Storage::Signed(64);
    }
}
/// Multiply by 255 in the original ndarray dtype before a separate cast stage.
pub fn multiply_bytes(values: &mut Buffer) -> Result<OperationEvent, TypedError> {
    if values.storage == Storage::Bool {
        values.storage = Storage::Signed(64);
    }
    values
        .storage
        .weak_integer(Scalar::Integer(0), 255, Operation::Multiply)?;
    let factor = values.storage.cast(Scalar::Integer(255));
    let mut flags = ErrorFlags::NONE;
    for value in &mut values.values {
        let outcome =
            values
                .storage
                .inplace_outcome(*value, factor, values.storage, Operation::Multiply)?;
        *value = outcome.value;
        flags = flags.union(outcome.flags);
    }
    Ok(event("multiply", flags))
}
/// Masked in-place byte scaling uses a strong integer factor and one on masked data.
pub fn multiply_masked_bytes(
    values: &mut Buffer,
    mask: &[bool],
) -> Result<OperationEvent, TypedError> {
    if mask.len() != values.values.len() {
        return Err(TypedError::Shape);
    }
    let mut flags = ErrorFlags::NONE;
    for (value, masked) in values.values.iter_mut().zip(mask) {
        let outcome = values.storage.inplace_outcome(
            *value,
            Scalar::Integer(if *masked { 1 } else { 255 }),
            Storage::Signed(64),
            Operation::Multiply,
        )?;
        *value = outcome.value;
        flags = flags.union(outcome.flags);
    }
    Ok(event("multiply", flags))
}
/// Explicit array casting with independently publishable status.
pub fn cast(values: &mut Buffer, target: Storage) -> OperationEvent {
    let mut flags = ErrorFlags::NONE;
    for value in &mut values.values {
        flags = flags.union(target.cast_flags(*value));
        *value = target.cast(*value);
    }
    values.storage = target;
    event("cast", flags)
}
/// Select typed LUT rows using ndarray.take(mode=clip).
pub fn take(lut: &Buffer, indices: &Indices) -> Result<Buffer, TypedError> {
    if lut.shape.len() != 2
        || lut.shape[1] != 4
        || lut.shape[0].checked_mul(4) != Some(lut.values.len())
        || (lut.shape[0] == 0 && !indices.values.is_empty())
    {
        return Err(TypedError::Shape);
    }
    let mut values = Vec::new();
    values
        .try_reserve_exact(
            indices
                .values
                .len()
                .checked_mul(4)
                .ok_or(TypedError::Capacity)?,
        )
        .map_err(|_| TypedError::Capacity)?;
    for &index in &indices.values {
        let row = index.clamp(0, lut.shape[0] as i128 - 1) as usize;
        values.extend_from_slice(&lut.values[row * 4..row * 4 + 4]);
    }
    let mut shape = indices.shape.clone();
    shape.push(4);
    Ok(Buffer {
        storage: lut.storage,
        shape,
        values,
    })
}
/// Assign scalar or elementwise opacity after clipping and optional multiplication.
pub fn assign_alpha(colors: &mut Buffer, alpha: &Buffer) -> Result<OperationEvent, TypedError> {
    if colors.shape.last() != Some(&4) || !colors.values.len().is_multiple_of(4) {
        return Err(TypedError::Shape);
    }
    let rows = colors.values.len() / 4;
    if alpha.values.len() != 1 && alpha.values.len() != rows {
        return Err(TypedError::Shape);
    }
    let mut flags = ErrorFlags::NONE;
    if alpha.shape.is_empty()
        && let Some(&value) = alpha.values.first()
    {
        flags = flags.union(colors.storage.cast_flags(value));
    }

    for (i, pixel) in colors.values.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let value = alpha.values[if alpha.values.len() == 1 { 0 } else { i }];
        flags = flags.union(colors.storage.cast_flags(value));
        pixel[3] = colors.storage.cast(value);
    }
    Ok(event("cast", flags))
}
/// Assign a live RGBA declaration to selected rows, returning conversion status.
pub fn assign_rows(
    colors: &mut Buffer,
    rows: &[bool],
    rgba: &Buffer,
) -> Result<OperationEvent, TypedError> {
    if colors.shape.last() != Some(&4)
        || rows.len().checked_mul(4) != Some(colors.values.len())
        || rgba.values.len() != 4
    {
        return Err(TypedError::Shape);
    }
    let mut flags = ErrorFlags::NONE;
    for (pixel, selected) in colors.values.as_chunks_mut::<4>().0.iter_mut().zip(rows) {
        if *selected {
            for (target, value) in pixel.iter_mut().zip(&rgba.values) {
                flags = flags.union(colors.storage.cast_flags(*value));
                *target = colors.storage.cast(*value);
            }
        }
    }
    Ok(event("cast", flags))
}
/// Clear bad rows only after the live transparent-bad declaration has been observed.
pub fn clear_bad(colors: &mut Buffer, bad: &[bool]) -> Result<(), TypedError> {
    if colors.values.len() != bad.len().checked_mul(4).ok_or(TypedError::Capacity)? {
        return Err(TypedError::Shape);
    }
    let zero = colors.storage.cast(Scalar::Integer(0));
    for (pixel, bad) in colors.values.as_chunks_mut::<4>().0.iter_mut().zip(bad) {
        if *bad {
            pixel.fill(zero);
        }
    }
    Ok(())
}
