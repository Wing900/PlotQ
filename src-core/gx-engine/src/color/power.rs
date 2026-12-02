//! One native power evaluation with source working/storage precision and status.
use crate::numeric::{
    Precision,
    diagnostics::{self, Outcome, unary::power_status},
};

/// Evaluate the array power loop once; half storage uses binary32 arithmetic.
pub fn evaluate(base: f64, exponent: f64, precision: Precision) -> Outcome {
    let working = if precision == Precision::F64 {
        Precision::F64
    } else {
        Precision::F32
    };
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
