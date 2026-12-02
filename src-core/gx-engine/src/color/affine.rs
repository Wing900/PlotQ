//! Explicit working precision and output assignment for normalization operations.
use crate::numeric::{
    Precision,
    diagnostics::{self, BinaryOperation, ErrorFlags, OperationEvent, Outcome},
};

/// NumPy weak Python-scalar conversion reports representability overflow only.
/// Its coercion precedes the ufunc loop and does not publish underflow/invalid casts.
pub fn weak_operand(value: f64, precision: Precision) -> Outcome {
    let converted = diagnostics::cast_float(value, precision);
    Outcome {
        value: converted.value,
        flags: if value.is_finite() && converted.value.is_infinite() {
            ErrorFlags::OVERFLOW
        } else {
            ErrorFlags::NONE
        },
    }
}

/// Evaluate once in the selected ufunc domain, then assign to output storage.
pub fn assignment(
    operation: BinaryOperation,
    working: Precision,
    target: Precision,
    value: f64,
    operand: f64,
) -> Outcome {
    let computed = diagnostics::binary(operation, working, value, operand);
    let stored = diagnostics::cast_float(computed.value, target);
    Outcome {
        value: stored.value,
        flags: computed.flags.union(stored.flags),
    }
}

/// Apply one source operation to a floating array, including masked underlying data.
pub fn array_assignment(
    values: &mut [f64],
    operation: BinaryOperation,
    working: Precision,
    target: Precision,
    operand: f64,
) -> OperationEvent {
    let mut flags = ErrorFlags::NONE;
    for value in values {
        let result = assignment(operation, working, target, *value, operand);
        *value = result.value;
        flags = flags.union(result.flags);
    }
    OperationEvent {
        operation: match operation {
            BinaryOperation::Add => "add",
            BinaryOperation::Subtract => "subtract",
            BinaryOperation::Multiply => "multiply",
            BinaryOperation::Divide => "divide",
        },
        flags,
        ignored_flags: ErrorFlags::NONE,
    }
}
