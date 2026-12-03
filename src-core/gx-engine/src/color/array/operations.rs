//! Typed out-of-place array operations for resident color source stages.
use crate::{
    color::typed::{Buffer, Operation, Scalar, Storage, TypedError},
    numeric::{
        Precision, broadcast,
        diagnostics::{self, BinaryOperation, ErrorFlags, OperationEvent},
    },
};

/// A new typed array and the status of the single operation that produced it.
pub struct Evaluated {
    /// Newly owned result storage, retaining the source promotion rule.
    pub values: Buffer,
    /// Diagnostic publication boundary before the next declaration is read.
    pub event: OperationEvent,
}
fn validate(values: &Buffer) -> Result<(), TypedError> {
    let count = values
        .shape
        .iter()
        .try_fold(1usize, |a, b| a.checked_mul(*b))
        .ok_or(TypedError::Capacity)?;
    if count == values.values.len() {
        Ok(())
    } else {
        Err(TypedError::Shape)
    }
}

/// Resolve the output declaration before any optional ufunc preparation casts.
pub fn output_storage(left: Storage, right: Storage, operation: BinaryOperation) -> Storage {
    let promoted = left.promoted(right);
    if matches!(operation, BinaryOperation::Divide) && !matches!(promoted, Storage::Float(_)) {
        Storage::Float(Precision::F64)
    } else {
        promoted
    }
}

/// Widen a captured operand at a separate small-input cast boundary.
pub fn promoted_operand(source: &Buffer, storage: Storage) -> Evaluated {
    let mut result = source.clone();
    let mut event = OperationEvent {
        operation: "cast",
        flags: ErrorFlags::NONE,
        ignored_flags: ErrorFlags::NONE,
    };
    if storage == Storage::Float(Precision::F64) {
        event = cast_double(&mut result);
    } else if matches!(source.storage, Storage::Float(_)) && matches!(storage, Storage::Float(_)) {
        // Losslessly widened half/single components already retain their payload bits.
        result.storage = storage;
    } else {
        result.values.iter_mut().for_each(|v| *v = storage.cast(*v));
        result.storage = storage;
    }
    Evaluated {
        values: result,
        event,
    }
}

/// Evaluate a broadcast binary ufunc into newly allocated promoted storage.
pub fn binary(
    left: &Buffer,
    right: &Buffer,
    operation: BinaryOperation,
) -> Result<Evaluated, TypedError> {
    validate(left)?;
    validate(right)?;
    let shape = broadcast::shape(&left.shape, &right.shape).ok_or(TypedError::Shape)?;
    let count = shape
        .iter()
        .try_fold(1usize, |a, b| a.checked_mul(*b))
        .ok_or(TypedError::Capacity)?;
    let storage = output_storage(left.storage, right.storage, operation);
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    let mut flags = ErrorFlags::NONE;
    for index in 0..count {
        let a = left.values[broadcast::source_index(&left.shape, &shape, index)];
        let b = right.values[broadcast::source_index(&right.shape, &shape, index)];
        let value = if let BinaryOperation::Divide = operation {
            let Storage::Float(precision) = storage else {
                unreachable!()
            };
            flags = flags
                .union(storage.cast_flags(a))
                .union(storage.cast_flags(b));
            let outcome = diagnostics::binary(operation, precision, a.float(), b.float());
            flags = flags.union(outcome.flags);
            Scalar::Float(outcome.value)
        } else {
            let operation = match operation {
                BinaryOperation::Add => Operation::Add,
                BinaryOperation::Subtract => Operation::Subtract,
                BinaryOperation::Multiply => Operation::Multiply,
                BinaryOperation::Divide => unreachable!(),
            };
            let outcome = storage.inplace_outcome(a, b, storage, operation)?;
            flags = flags.union(outcome.flags);
            outcome.value
        };
        values.push(value);
    }
    let operation = match operation {
        BinaryOperation::Add => "add",
        BinaryOperation::Subtract => "subtract",
        BinaryOperation::Multiply => "multiply",
        BinaryOperation::Divide => "divide",
    };
    Ok(Evaluated {
        values: Buffer {
            storage,
            shape,
            values,
        },
        event: OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        },
    })
}

/// Power uses the exponent's broadcast stride to select the ndarray scalar-exponent loop.
pub fn power(left: &Buffer, right: &Buffer) -> Result<Evaluated, TypedError> {
    validate(left)?;
    validate(right)?;
    let shape = broadcast::shape(&left.shape, &right.shape).ok_or(TypedError::Shape)?;
    let count = shape
        .iter()
        .try_fold(1usize, |a, b| a.checked_mul(*b))
        .ok_or(TypedError::Capacity)?;
    let storage = left.storage.promoted(right.storage);
    let Storage::Float(precision) = storage else {
        return Err(TypedError::Shape);
    };
    let scalar_exponent =
        right.shape.is_empty() || (right.shape.last() == Some(&1) && shape.last() != Some(&1));
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    let mut flags = ErrorFlags::NONE;
    for index in 0..count {
        let a = left.values[broadcast::source_index(&left.shape, &shape, index)];
        let b = right.values[broadcast::source_index(&right.shape, &shape, index)];
        let outcome =
            crate::color::power::evaluate_array(a.float(), b.float(), precision, scalar_exponent);
        values.push(Scalar::Float(outcome.value));
        flags = flags.union(outcome.flags);
    }
    Ok(Evaluated {
        values: Buffer {
            storage,
            shape,
            values,
        },
        event: OperationEvent {
            operation: "power",
            flags,
            ignored_flags: ErrorFlags::NONE,
        },
    })
}

/// Clip with Python floating 0.0/1.0 bounds, promoting integer inputs to binary64.
pub fn clip_float_bounds(values: &mut Buffer) {
    if !matches!(values.storage, Storage::Float(_)) {
        values.storage = Storage::Float(Precision::F64);
        for value in &mut values.values {
            *value = values.storage.cast(*value);
        }
    }
    for value in &mut values.values {
        *value = values.storage.clip_unit(*value);
    }
}

/// Explicit widening to LUT binary64 storage, preserving half payloads and single cast events.
pub fn cast_double(values: &mut Buffer) -> OperationEvent {
    let mut flags = ErrorFlags::NONE;
    for value in &mut values.values {
        let converted = if values.storage == Storage::Float(Precision::F32) {
            let result = crate::numeric::float_storage::cast_widened_single(value.float());
            flags = flags.union(result.flags);
            result.value
        } else {
            value.float()
        };
        *value = Scalar::Float(converted);
    }
    values.storage = Storage::Float(Precision::F64);
    OperationEvent {
        operation: "cast",
        flags,
        ignored_flags: ErrorFlags::NONE,
    }
}

/// Copy one column from an already captured two-dimensional data declaration.
pub fn column(source: &Buffer, column: usize) -> Result<Buffer, TypedError> {
    if source.shape.len() != 2
        || column >= source.shape[1]
        || source.shape[0].checked_mul(source.shape[1]) != Some(source.values.len())
    {
        return Err(TypedError::Shape);
    }
    let values = source
        .values
        .chunks_exact(source.shape[1])
        .map(|row| row[column])
        .collect();
    Ok(Buffer {
        storage: source.storage,
        shape: vec![source.shape[0]],
        values,
    })
}

/// Select a contiguous source slice without a numerical conversion.
pub fn slice(source: &Buffer, start: usize, end: usize) -> Result<Buffer, TypedError> {
    if source.shape.len() != 1 || start > end || end > source.values.len() {
        return Err(TypedError::Shape);
    }
    Ok(Buffer {
        storage: source.storage,
        shape: vec![end - start],
        values: source.values[start..end].to_vec(),
    })
}
