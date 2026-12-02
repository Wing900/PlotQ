//! Status classification of an already evaluated native transcendental operation.
//! Half-storage ufuncs use F32 working results followed by `cast_float(F16)`;
//! callers union these flags into the original single source operation event.
use super::{ErrorFlags, Precision, signaling, tiny};

/// Unary operations with shared source floating-status semantics.
#[derive(Clone, Copy, Debug)]
pub enum UnaryOperation {
    /// Natural, binary, or decimal logarithm; their error domains are identical.
    Logarithm,
    /// Square root.
    SquareRoot,
    /// Natural exponential.
    Exponential,
}
/// Classify an already computed result at its arithmetic working precision.
/// This never reevaluates the transcendental function to manufacture a status.
pub fn unary_status(
    operation: UnaryOperation,
    working: Precision,
    input: f64,
    result: f64,
) -> ErrorFlags {
    if signaling(input) {
        return ErrorFlags::INVALID;
    }
    match operation {
        UnaryOperation::Logarithm if input == 0. => ErrorFlags::DIVIDE,
        UnaryOperation::Logarithm | UnaryOperation::SquareRoot if input < 0. => ErrorFlags::INVALID,
        UnaryOperation::Exponential if input.is_finite() && result.is_infinite() => {
            ErrorFlags::OVERFLOW
        }
        UnaryOperation::Exponential if input.is_finite() && tiny(result, working) => {
            ErrorFlags::UNDERFLOW
        }
        _ => ErrorFlags::NONE,
    }
}
/// Status of an evaluated power at F32/F64 working precision, before half storage.
/// The source power kernels retain a no-error exponent-one shortcut; their other
/// finite nonzero-base subnormal results report underflow even when exactly binary.
pub fn power_status(working: Precision, base: f64, exponent: f64, result: f64) -> ErrorFlags {
    if signaling(base) || signaling(exponent) {
        return ErrorFlags::INVALID;
    }
    if base == 0. && exponent.is_finite() && exponent < 0. {
        return ErrorFlags::DIVIDE;
    }
    if base.is_finite() && base < 0. && exponent.is_finite() && exponent != exponent.trunc() {
        return ErrorFlags::INVALID;
    }
    if base.is_finite() && exponent.is_finite() {
        if result.is_infinite() {
            return ErrorFlags::OVERFLOW;
        }
        if base != 0. && exponent != 1. && tiny(result, working) {
            return ErrorFlags::UNDERFLOW;
        }
    }
    ErrorFlags::NONE
}
