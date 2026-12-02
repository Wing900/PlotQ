//! Proven native transcendental loops with results and status from one evaluation.
use super::{Float16, diagnostics::ErrorFlags, half_storage};
use matplotlib_gx_numeric_runtime as runtime;
/// Platform environment/declaration errors; never trigger a second solver.
pub use runtime::RuntimeError;

/// Source functions whose scalar, contiguous and strided loops match the runtime.
#[derive(Clone, Copy, Debug)]
pub enum Operation {
    /// Natural logarithm with system source-loop semantics.
    Ln,
    /// Explicit NumPy binary32 AVX2/FMA source-loop semantics.
    LnFma32,
    /// Binary logarithm with verified source loops.
    Log2,
    /// Decimal logarithm with verified source loops.
    Log10,
    /// Binary exponential.
    Exp2,
    /// Hyperbolic sine.
    Sinh,
    /// Inverse hyperbolic sine.
    Asinh,
}
impl Operation {
    fn native(self) -> runtime::Operation {
        match self {
            Self::Ln => runtime::Operation::Ln,
            Self::LnFma32 => runtime::Operation::LnFma32,
            Self::Log2 => runtime::Operation::Log2,
            Self::Log10 => runtime::Operation::Log10,
            Self::Exp2 => runtime::Operation::Exp2,
            Self::Sinh => runtime::Operation::Sinh,
            Self::Asinh => runtime::Operation::Asinh,
        }
    }
    /// Original NumPy operation name used by the host error publisher.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ln | Self::LnFma32 => "log",
            Self::Log2 => "log2",
            Self::Log10 => "log10",
            Self::Exp2 => "exp2",
            Self::Sinh => "sinh",
            Self::Asinh => "arcsinh",
        }
    }
}
use super::runtime_status::flags;
/// Evaluate a native f64 batch once, preserving the caller's floating environment.
pub fn evaluate_f64(
    operation: Operation,
    input: &[f64],
    output: &mut [f64],
) -> Result<ErrorFlags, RuntimeError> {
    runtime::evaluate_f64(operation.native(), input, None, output).map(flags)
}
/// Evaluate a native f32 batch once, preserving the caller's floating environment.
pub fn evaluate_f32(
    operation: Operation,
    input: &[f32],
    output: &mut [f32],
) -> Result<ErrorFlags, RuntimeError> {
    runtime::evaluate_f32(operation.native(), input, None, output).map(flags)
}
/// Half storage uses one f32 working evaluation followed by explicit half casts.
/// Cast statuses are aggregated into the same original source operation event.
pub fn evaluate_f16(
    operation: Operation,
    input: &[Float16],
    output: &mut [Float16],
) -> Result<ErrorFlags, RuntimeError> {
    if matches!(operation, Operation::LnFma32) {
        return Err(RuntimeError::Declaration);
    }
    if input.len() != output.len() {
        return Err(RuntimeError::Length);
    }
    // The source half loop preserves signaling NaN payload bits during storage
    // expansion. Generic half conversions quiet them before the libm operation.
    let working = input
        .iter()
        .map(|value| f32::from_bits(half_storage::expand(value.to_bits())))
        .collect::<Vec<_>>();
    let mut result = vec![0_f32; input.len()];
    let mut status = evaluate_f32(operation, &working, &mut result)?;
    for (target, value) in output.iter_mut().zip(result) {
        let (bits, cast_status) = half_storage::pack(value.to_bits());
        *target = Float16::from_bits(bits);
        status = status.union(cast_status);
    }
    Ok(status)
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod log_reference_tests;

#[cfg(test)]
mod natural_reference_tests;
