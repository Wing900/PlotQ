//! One native power evaluation with source working/storage precision and status.
use crate::numeric::{
    Precision,
    diagnostics::{
        self, BinaryOperation, ErrorFlags, Outcome,
        unary::{UnaryOperation, power_status, unary_status},
    },
};

/// Evaluate an array with the standard scalar exponent declaration.
pub fn evaluate(base: f64, exponent: f64, precision: Precision) -> Outcome {
    evaluate_array(base, exponent, precision, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_numpy_exponent_shapes() {
        let cases: &[(Precision, f64, f64, bool, f64, u8)] = include!("power_reference.rs");
        let mut failures = Vec::new();
        for &(precision, base, exponent, scalar, expected, flags) in cases {
            let result = evaluate_array(base, exponent, precision, scalar);
            if result.flags.bits() != flags
                || !(if expected.is_nan() {
                    result.value.is_nan()
                } else {
                    result.value.to_bits() == expected.to_bits()
                })
            {
                failures.push(format!("{precision:?} {base} ** {exponent}, scalar={scalar}: ({}, {}) expected ({expected}, {flags})", result.value, result.flags.bits()));
            }
        }
        assert!(
            failures.is_empty(),
            "{} failures:\n{}",
            failures.len(),
            failures
                .iter()
                .take(30)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// Evaluate once with explicit iterator mode; zero-stride exponents select fast loops.
pub fn evaluate_array(
    base: f64,
    exponent: f64,
    precision: Precision,
    scalar_exponent: bool,
) -> Outcome {
    let working = if precision == Precision::F64 {
        Precision::F64
    } else {
        Precision::F32
    };
    if scalar_exponent && precision != Precision::F16 {
        if exponent == 0. {
            return Outcome {
                value: 1.,
                flags: ErrorFlags::NONE,
            };
        }
        if exponent == 1. {
            return Outcome {
                value: precision.round(base),
                flags: ErrorFlags::NONE,
            };
        }
        if exponent == 2. {
            return diagnostics::binary(BinaryOperation::Multiply, precision, base, base);
        }
        if exponent == -1. {
            return diagnostics::binary(BinaryOperation::Divide, precision, 1., base);
        }
        if exponent == 0.5 {
            let result = if working == Precision::F64 {
                base.sqrt()
            } else {
                f64::from((base as f32).sqrt())
            };
            let flags = unary_status(UnaryOperation::SquareRoot, working, base, result);
            let stored = diagnostics::cast_float(result, precision);
            return Outcome {
                value: stored.value,
                flags: flags.union(stored.flags),
            };
        }
    }
    let result = match working {
        Precision::F64 => base.powf(exponent),
        _ => f64::from((base as f32).powf(exponent as f32)),
    };
    let flags = power_status(working, base, exponent, result);
    let stored = diagnostics::cast_float(result, precision);
    Outcome {
        value: stored.value,
        flags: flags.union(stored.flags),
    }
}
