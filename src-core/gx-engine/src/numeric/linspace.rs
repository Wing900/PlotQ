//! Endpoint-inclusive binary64 sampling with ordered NumPy operation status.
use super::{
    Precision,
    diagnostics::{BinaryOperation, ErrorFlags, OperationEvent, binary},
};

/// Ephemeral samples and operation events, without a cache or host policy.
#[derive(Clone, Debug)]
pub struct Samples {
    /// Values in directed endpoint order, including nonfinite IEEE results.
    pub values: Vec<f64>,
    /// Status aggregated once per source operation, in evaluation order.
    pub diagnostics: Vec<OperationEvent>,
}

fn event(events: &mut Vec<OperationEvent>, operation: &'static str, flags: ErrorFlags) {
    if flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        });
    }
}

/// Match scalar-endpoint `linspace` arithmetic, including singleton and underflow paths.
pub fn linspace_f64(
    start: f64,
    stop: f64,
    count: usize,
) -> Result<Samples, std::collections::TryReserveError> {
    let mut values = Vec::new();
    values.try_reserve_exact(count)?;
    values.extend((0..count).map(|i| i as f64));
    let mut diagnostics = Vec::new();
    let delta = binary(BinaryOperation::Subtract, Precision::F64, stop, start);
    event(&mut diagnostics, "subtract", delta.flags);
    let factor = if count > 1 {
        let divisor = (count - 1) as f64;
        let step = binary(
            BinaryOperation::Divide,
            Precision::F64,
            delta.value,
            divisor,
        );
        event(&mut diagnostics, "scalar divide", step.flags);
        if step.value == 0.0 {
            let mut flags = ErrorFlags::NONE;
            for value in &mut values {
                let result = binary(BinaryOperation::Divide, Precision::F64, *value, divisor);
                *value = result.value;
                flags = flags.union(result.flags);
            }
            event(&mut diagnostics, "divide", flags);
            delta.value
        } else {
            step.value
        }
    } else {
        delta.value
    };
    let mut flags = ErrorFlags::NONE;
    for value in &mut values {
        let result = binary(BinaryOperation::Multiply, Precision::F64, *value, factor);
        *value = result.value;
        flags = flags.union(result.flags);
    }
    event(&mut diagnostics, "multiply", flags);
    flags = ErrorFlags::NONE;
    for value in &mut values {
        let result = binary(BinaryOperation::Add, Precision::F64, *value, start);
        *value = result.value;
        flags = flags.union(result.flags);
    }
    event(&mut diagnostics, "add", flags);
    if count > 1 {
        values[count - 1] = stop;
    }
    Ok(Samples {
        values,
        diagnostics,
    })
}
