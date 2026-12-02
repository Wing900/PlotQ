//! Typed multivariate RGBA accumulation, independent of Python callback dispatch.
use super::typed::{Buffer, Operation, Scalar, Storage, TypedError};
use crate::numeric::diagnostics::{ErrorFlags, OperationEvent};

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
    accumulate_part(target, source, false)?;
    accumulate_part(target, source, true)?;
    Ok(())
}

/// One original ndarray operation, allowing writeback and notification before the next.
pub fn accumulate_part(
    target: &mut Buffer,
    source: &Buffer,
    alpha: bool,
) -> Result<OperationEvent, TypedError> {
    if rows(target)? != rows(source)? {
        return Err(TypedError::Shape);
    }
    let operation = if alpha {
        Operation::Multiply
    } else {
        Operation::Add
    };
    target.storage.inplace(
        Scalar::Integer(0),
        Scalar::Integer(0),
        source.storage,
        operation,
    )?;
    let mut flags = ErrorFlags::NONE;
    for (i, (left, right)) in target.values.iter_mut().zip(&source.values).enumerate() {
        if (i % 4 == 3) != alpha {
            continue;
        }
        let result = target
            .storage
            .inplace_outcome(*left, *right, source.storage, operation)?;
        *left = result.value;
        flags = flags.union(result.flags);
    }
    Ok(OperationEvent {
        operation: if alpha { "multiply" } else { "add" },
        flags,
        ignored_flags: ErrorFlags::NONE,
    })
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
        subtract_event(target, components)?;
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

/// Subtractive RGB stage, published before the dynamic get_bad callback.
pub fn subtract_event(
    target: &mut Buffer,
    components: usize,
) -> Result<OperationEvent, TypedError> {
    rows(target)?;
    if components == 0 {
        return Err(TypedError::Shape);
    }
    let amount = (components - 1) as i128;
    target
        .storage
        .weak_integer(Scalar::Integer(0), amount, Operation::Subtract)?;
    let right = target.storage.cast(Scalar::Integer(amount));
    let mut flags = ErrorFlags::NONE;
    for (i, value) in target.values.iter_mut().enumerate() {
        if i % 4 != 3 {
            let result = target.storage.inplace_outcome(
                *value,
                right,
                target.storage,
                Operation::Subtract,
            )?;
            *value = result.value;
            flags = flags.union(result.flags);
        }
    }
    Ok(OperationEvent {
        operation: "subtract",
        flags,
        ignored_flags: ErrorFlags::NONE,
    })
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
    opacity_event(target, alpha, clip).map(|_| ())
}
/// One in-place opacity multiply stage, retaining its native status.
pub fn opacity_event(
    target: &mut Buffer,
    alpha: &Buffer,
    clip: bool,
) -> Result<OperationEvent, TypedError> {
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
    let mut flags = ErrorFlags::NONE;
    for (i, pixel) in target.values.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let value = alpha.values[if alpha.values.len() == 1 { 0 } else { i }];
        let value = if clip {
            alpha.storage.clip_unit(value)
        } else {
            value
        };
        let result =
            target
                .storage
                .inplace_outcome(pixel[3], value, alpha_storage, Operation::Multiply)?;
        pixel[3] = result.value;
        flags = flags.union(result.flags);
    }
    Ok(OperationEvent {
        operation: "multiply",
        flags,
        ignored_flags: ErrorFlags::NONE,
    })
}

/// Quantize after alpha application, retaining the multiplication's source dtype.
pub fn bytes(source: &Buffer) -> Result<Buffer, TypedError> {
    bytes_events(source).map(|(buffer, _)| buffer)
}

/// Separate multiply and cast statuses in original NumPy operation order.
pub fn bytes_events(source: &Buffer) -> Result<(Buffer, [OperationEvent; 2]), TypedError> {
    rows(source)?;
    source.storage.byte(Scalar::Integer(0))?;
    let mut values = Vec::new();
    values
        .try_reserve_exact(source.values.len())
        .map_err(|_| TypedError::Capacity)?;
    let (mut multiply, mut cast) = (ErrorFlags::NONE, ErrorFlags::NONE);
    for &value in &source.values {
        if source.storage == Storage::Bool {
            values.push(Scalar::Integer(if value.integer() == 0 { 0 } else { 255 }));
            continue;
        }
        let result = source.storage.inplace_outcome(
            value,
            source.storage.cast(Scalar::Integer(255)),
            source.storage,
            Operation::Multiply,
        )?;
        multiply = multiply.union(result.flags);
        cast = cast.union(Storage::Unsigned(8).cast_flags(result.value));
        values.push(Storage::Unsigned(8).cast(result.value));
    }
    let output = Buffer {
        storage: Storage::Unsigned(8),
        values,
        shape: source.shape.clone(),
    };
    Ok((
        output,
        [
            OperationEvent {
                operation: "multiply",
                flags: multiply,
                ignored_flags: ErrorFlags::NONE,
            },
            OperationEvent {
                operation: "cast",
                flags: cast,
                ignored_flags: ErrorFlags::NONE,
            },
        ],
    ))
}
