//! Typed multivariate RGBA accumulation, independent of Python callback dispatch.
use super::typed::{Buffer, Operation, Scalar, Storage, TypedError};

fn rows(buffer: &Buffer) -> Result<usize, TypedError> {
    if buffer.shape.last() != Some(&4)
        || !buffer.values.len().is_multiple_of(4)
        || buffer
            .shape
            .iter()
            .try_fold(1usize, |a, b| a.checked_mul(*b))
            != Some(buffer.values.len())
    {
        return Err(TypedError::Shape);
    }
    Ok(buffer.values.len() / 4)
}

/// Add RGB and multiply alpha into the first callback's mutable RGBA declaration.
pub fn accumulate(target: &mut Buffer, source: &Buffer) -> Result<(), TypedError> {
    if rows(target)? != rows(source)? {
        return Err(TypedError::Shape);
    }
    target.storage.inplace(
        Scalar::Integer(0),
        Scalar::Integer(0),
        source.storage,
        Operation::Add,
    )?;
    for (i, (left, right)) in target.values.iter_mut().zip(&source.values).enumerate() {
        *left = target.storage.inplace(
            *left,
            *right,
            source.storage,
            if i % 4 == 3 {
                Operation::Multiply
            } else {
                Operation::Add
            },
        )?;
    }
    Ok(())
}

/// Apply subtractive mode and the combined bad mask before alpha conversion callbacks.
pub fn prepare(
    target: &mut Buffer,
    bad: &[bool],
    components: usize,
    subtract: bool,
    bad_color: [f64; 4],
) -> Result<(), TypedError> {
    let count = rows(target)?;
    if components == 0 || bad.len() != count {
        return Err(TypedError::Shape);
    }
    if subtract {
        let amount = (components - 1) as i128;
        target
            .storage
            .weak_integer(Scalar::Integer(0), amount, Operation::Subtract)?;
        for (i, value) in target.values.iter_mut().enumerate() {
            if i % 4 != 3 {
                *value = target
                    .storage
                    .weak_integer(*value, amount, Operation::Subtract)?;
            }
        }
    }
    for (pixel, invalid) in target.values.as_chunks_mut::<4>().0.iter_mut().zip(bad) {
        if *invalid {
            for (value, color) in pixel.iter_mut().zip(bad_color) {
                *value = target.storage.cast(Scalar::Float(color));
            }
        }
    }
    Ok(())
}

/// Clip into a separate ndarray result while the first callback array keeps its raw sum.
pub fn clipped(source: &Buffer) -> Result<Buffer, TypedError> {
    rows(source)?;
    let mut values = Vec::new();
    values
        .try_reserve_exact(source.values.len())
        .map_err(|_| TypedError::Capacity)?;
    values.extend(source.values.iter().map(|&v| source.storage.clip_unit(v)));
    Ok(Buffer {
        storage: if source.storage == Storage::Bool {
            Storage::Signed(64)
        } else {
            source.storage
        },
        values,
        shape: source.shape.clone(),
    })
}

/// Multiply opacity using alpha's dtype and standard same-kind output assignment.
pub fn opacity(target: &mut Buffer, alpha: &Buffer, clip: bool) -> Result<(), TypedError> {
    let count = rows(target)?;
    if alpha.values.len() != 1 && alpha.values.len() != count {
        return Err(TypedError::Shape);
    }
    let alpha_storage = if clip && alpha.storage == Storage::Bool {
        Storage::Signed(64)
    } else {
        alpha.storage
    };
    target.storage.inplace(
        Scalar::Integer(1),
        Scalar::Integer(1),
        alpha_storage,
        Operation::Multiply,
    )?;
    for (i, pixel) in target.values.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let value = alpha.values[if alpha.values.len() == 1 { 0 } else { i }];
        let value = if clip {
            alpha.storage.clip_unit(value)
        } else {
            value
        };
        pixel[3] = target
            .storage
            .inplace(pixel[3], value, alpha_storage, Operation::Multiply)?;
    }
    Ok(())
}

/// Quantize after alpha application, retaining the multiplication's source dtype.
pub fn bytes(source: &Buffer) -> Result<Buffer, TypedError> {
    rows(source)?;
    source.storage.byte(Scalar::Integer(0))?;
    let mut values = Vec::new();
    values
        .try_reserve_exact(source.values.len())
        .map_err(|_| TypedError::Capacity)?;
    for &value in &source.values {
        values.push(Scalar::Integer(i128::from(source.storage.byte(value)?)));
    }
    Ok(Buffer {
        storage: Storage::Unsigned(8),
        values,
        shape: source.shape.clone(),
    })
}
