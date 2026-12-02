//! Selection-only scalar predicates and spacing; never renders label strings.
use crate::solve::axis::logit_selection::Key;
use crate::{
    numeric::{
        Precision,
        diagnostics::{
            BinaryOperation, ErrorFlags, OperationEvent, binary, cast_float,
            unary::{UnaryOperation, unary_status},
        },
    },
    solve::axis::formatter_stages::{Stage, StageError},
};

fn event(events: &mut Vec<OperationEvent>, operation: &'static str, flags: ErrorFlags) {
    if flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        });
    }
}

/// Check a decimal power after the host has dispatched explicit scalar callbacks.
pub fn decade(value: f64, precision: Precision) -> bool {
    if !value.is_finite() {
        return false;
    }
    if value == 0.0 {
        return true;
    }
    let logarithm = precision.ln(value.abs()) / 10_f64.ln();
    let integer = logarithm.round_ties_even();
    (logarithm - integer).abs() <= 1e-8 + 1e-7 * integer.abs()
}

/// Generator predicate in source short-circuit order, with terminal conversions
/// deferred until preceding scalar diagnostics have been published.
pub fn ideal(locations: &[f64], precision: Precision, numpy_scalar: bool) -> Stage<bool> {
    let mut diagnostics = Vec::new();
    for &value in locations {
        if decade(value, precision) {
            continue;
        }
        let complement = binary(BinaryOperation::Subtract, precision, 1.0, value);
        if numpy_scalar {
            event(&mut diagnostics, "scalar subtract", complement.flags);
        }
        if decade(complement.value, precision) {
            continue;
        }
        let doubled = binary(BinaryOperation::Multiply, precision, 2.0, value);
        if numpy_scalar {
            event(&mut diagnostics, "scalar multiply", doubled.flags);
        }
        let error = if doubled.value.is_nan() {
            Some(StageError::NanInteger)
        } else if doubled.value.is_infinite() {
            Some(StageError::InfiniteInteger)
        } else {
            None
        };
        if let Some(error) = error {
            return Stage {
                result: Err(error),
                diagnostics,
            };
        }
        let rounded = doubled.value.round_ties_even();
        let close =
            (doubled.value - rounded).abs() <= 1e-9 * doubled.value.abs().max(rounded.abs());
        if !(close && rounded == 1.0) {
            return Stage {
                result: Ok(false),
                diagnostics,
            };
        }
    }
    Stage {
        result: Ok(true),
        diagnostics,
    }
}

fn vector(
    values: &mut [f64],
    precision: Precision,
    operation: BinaryOperation,
    left_constant: Option<f64>,
    right: f64,
) -> ErrorFlags {
    let mut flags = ErrorFlags::NONE;
    for value in values {
        let (a, b) = left_constant.map_or((*value, right), |left| (left, *value));
        let result = binary(operation, precision, a, b);
        flags = flags.union(result.flags);
        *value = result.value;
    }
    flags
}

/// Prepare spacing keys from the owner's copied array. The owner length is read
/// only after these vector operations have published their diagnostics.
pub fn spacing(locations: &[f64], precision: Precision) -> Stage<Vec<Key>> {
    let mut diagnostics = Vec::new();
    let mut values = locations.to_vec();
    let flags = vector(
        &mut values,
        precision,
        BinaryOperation::Divide,
        Some(1.0),
        0.0,
    );
    event(&mut diagnostics, "divide", flags);
    let flags = vector(&mut values, precision, BinaryOperation::Subtract, None, 1.0);
    event(&mut diagnostics, "subtract", flags);
    let mut flags = ErrorFlags::NONE;
    for value in &mut values {
        let working = if precision == Precision::F16 {
            Precision::F32
        } else {
            precision
        };
        let result = working.ln(*value);
        flags = flags.union(unary_status(
            UnaryOperation::Logarithm,
            working,
            *value,
            result,
        ));
        let converted = cast_float(result, precision);
        flags = flags.union(converted.flags);
        *value = -converted.value;
    }
    event(&mut diagnostics, "log", flags);
    let mut differences = Vec::with_capacity(values.len().saturating_sub(1));
    let mut flags = ErrorFlags::NONE;
    for pair in values.windows(2) {
        let result = binary(BinaryOperation::Subtract, precision, pair[1], pair[0]);
        differences.push(result.value);
        flags = flags.union(result.flags);
    }
    event(&mut diagnostics, "subtract", flags);
    let mut keys = Vec::with_capacity(differences.len() + 1);
    let mut flags = ErrorFlags::NONE;
    for index in 0..=differences.len() {
        let left = index.checked_sub(1).map(|i| differences[i]);
        let right = differences.get(index).copied();
        let (a, b) = (
            left.unwrap_or(f64::INFINITY),
            right.unwrap_or(f64::INFINITY),
        );
        let minimum = if a.is_nan() || b.is_nan() {
            f64::NAN
        } else {
            a.min(b)
        };
        let total = binary(
            BinaryOperation::Add,
            Precision::F64,
            left.unwrap_or(0.0),
            right.unwrap_or(0.0),
        );
        keys.push(Key {
            minimum,
            total: total.value,
        });
        flags = flags.union(total.flags);
    }
    event(&mut diagnostics, "add", flags);
    Stage {
        result: Ok(keys),
        diagnostics,
    }
}
