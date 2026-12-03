//! Array-valued Logit predicate arithmetic, separated at diagnostic checkpoints.
use super::formatter_stages::Stage;
use crate::numeric::{
    Precision,
    diagnostics::{
        BinaryOperation, ErrorFlags, OperationEvent, binary, cast_float,
        unary::{UnaryOperation, unary_status},
    },
};
use crate::solve::range::margin_integer::IntegerPrecision;

/// Explicit array element storage; complex values retain both components.
#[derive(Clone, Copy)]
pub enum Value {
    /// Floating array element.
    Real(f64, Precision),
    /// Integer array element and checked wrapping rules.
    Integer(i128, IntegerPrecision),
    /// Complex array element with component precision.
    Complex(f64, f64, Precision),
}

fn event(operation: &'static str, flags: ErrorFlags) -> Vec<OperationEvent> {
    if flags == ErrorFlags::NONE {
        Vec::new()
    } else {
        vec![OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        }]
    }
}

/// Scalar-sized array decade check. Shape truth is validated by the host first.
pub fn decade(value: Value, scalar_absolute: bool) -> Stage<bool> {
    match matplotlib_gx_numeric_runtime::scoped_kernel::run(|| decade_inner(value, scalar_absolute))
    {
        Ok((result, _)) => result,
        Err(error) => Stage {
            result: Err(super::formatter_stages::StageError::Environment(error)),
            diagnostics: Vec::new(),
        },
    }
}

fn decade_inner(value: Value, scalar_absolute: bool) -> Stage<bool> {
    let mut diagnostics = Vec::new();
    let (absolute, precision, finite, zero) = match value {
        Value::Real(value, precision) => (value.abs(), precision, value.is_finite(), value == 0.),
        Value::Integer(value, storage) => {
            let precision = match storage.bits() {
                8 => Precision::F16,
                16 => Precision::F32,
                _ => Precision::F64,
            };
            if scalar_absolute && storage.wrap(value.abs()) < 0 {
                diagnostics = event("scalar absolute", ErrorFlags::OVERFLOW);
            }
            (
                storage.wrap(value.abs()) as f64,
                precision,
                true,
                value == 0,
            )
        }
        Value::Complex(real, imaginary, precision) => {
            let magnitude = if !real.is_finite() || !imaginary.is_finite() {
                0.0
            } else if precision == Precision::F32 {
                (real as f32).hypot(imaginary as f32) as f64
            } else {
                real.hypot(imaginary)
            };
            (
                magnitude,
                precision,
                real.is_finite() && imaginary.is_finite(),
                real == 0. && imaginary == 0.,
            )
        }
    };
    if !finite || zero {
        return Stage {
            result: Ok(zero),
            diagnostics: Vec::new(),
        };
    }
    let tail = absolute_decade_inner(absolute, precision);
    diagnostics.extend(tail.diagnostics);
    Stage {
        result: tail.result,
        diagnostics,
    }
}

/// Continue a decade check after explicit user absolute-value conversion.
/// Finite and zero guards apply to the original object before this operation.
pub fn absolute_decade(absolute: f64, precision: Precision) -> Stage<bool> {
    match matplotlib_gx_numeric_runtime::scoped_kernel::run(|| {
        absolute_decade_inner(absolute, precision)
    }) {
        Ok((result, _)) => result,
        Err(error) => Stage {
            result: Err(super::formatter_stages::StageError::Environment(error)),
            diagnostics: Vec::new(),
        },
    }
}

fn absolute_decade_inner(absolute: f64, precision: Precision) -> Stage<bool> {
    let working = if precision == Precision::F16 {
        Precision::F32
    } else {
        precision
    };
    let logarithm = working.ln(absolute);
    let flags = unary_status(UnaryOperation::Logarithm, working, absolute, logarithm);
    let converted = cast_float(logarithm, precision);
    let logarithm = converted.value / 10_f64.ln();
    let rounded = logarithm.round_ties_even();
    let diagnostics = event("log", flags.union(converted.flags));
    Stage {
        result: Ok(
            logarithm == rounded || (logarithm - rounded).abs() <= 1e-8 + 1e-7 * rounded.abs()
        ),
        diagnostics,
    }
}

/// The source array subtraction wraps integers without scalar overflow warnings.
pub fn complement(value: Value) -> (Value, ErrorFlags) {
    match value {
        Value::Integer(value, storage) => (
            Value::Integer(storage.wrap(1 - value), storage),
            ErrorFlags::NONE,
        ),
        Value::Real(value, precision) => {
            let result = binary(BinaryOperation::Subtract, precision, 1., value);
            (Value::Real(result.value, precision), result.flags)
        }
        Value::Complex(real, imaginary, precision) => {
            let real = binary(BinaryOperation::Subtract, precision, 1., real);
            let imaginary = binary(BinaryOperation::Subtract, precision, 0., imaginary);
            (
                Value::Complex(real.value, imaginary.value, precision),
                real.flags.union(imaginary.flags),
            )
        }
    }
}

/// Execute the full complex multiply, including zero cross terms and their flags.
pub fn doubled(value: Value) -> (Value, ErrorFlags) {
    match value {
        Value::Integer(value, storage) => (
            Value::Integer(storage.wrap(2 * value), storage),
            ErrorFlags::NONE,
        ),
        Value::Real(value, precision) => {
            let result = binary(BinaryOperation::Multiply, precision, 2., value);
            (Value::Real(result.value, precision), result.flags)
        }
        Value::Complex(real, imaginary, precision) => {
            let a = binary(BinaryOperation::Multiply, precision, 2., real);
            let b = binary(BinaryOperation::Multiply, precision, 0., imaginary);
            let c = binary(BinaryOperation::Multiply, precision, 2., imaginary);
            let d = binary(BinaryOperation::Multiply, precision, 0., real);
            let re = binary(BinaryOperation::Subtract, precision, a.value, b.value);
            let im = binary(BinaryOperation::Add, precision, c.value, d.value);
            (
                Value::Complex(re.value, im.value, precision),
                a.flags
                    .union(b.flags)
                    .union(c.flags)
                    .union(d.flags)
                    .union(re.flags)
                    .union(im.flags),
            )
        }
    }
}
