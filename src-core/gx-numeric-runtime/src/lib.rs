//! Isolated, safe batch interface to system libm with scoped floating status.
//!
//! Pure kernels evaluate once and restore the thread's floating environment and errno.
//! Explicit object-operation tokens preserve the source loop status lifetime.
//! No user callbacks or shared mutable state cross the FFI.
pub mod complex;
mod complex_ffi;
pub mod complex_power;
mod complex_power_ffi;
#[cfg(test)]
mod complex_tests;
mod ffi;
pub mod object_status;
mod object_status_ffi;
pub mod scoped_kernel;

/// Native function selected through a checked, closed ABI enumeration.
#[derive(Clone, Copy, Debug)]
#[repr(u32)]
pub enum Operation {
    /// Natural logarithm.
    Ln = 1,
    /// Binary logarithm.
    Log2 = 2,
    /// Decimal logarithm.
    Log10 = 3,
    /// Square root.
    Sqrt = 4,
    /// Natural exponential.
    Exp = 5,
    /// Binary exponential.
    Exp2 = 6,
    /// Hyperbolic sine.
    Sinh = 7,
    /// Inverse hyperbolic sine.
    Asinh = 8,
    /// Exponential minus one.
    Expm1 = 9,
    /// Natural logarithm of one plus the input.
    Log1p = 10,
    /// Power, with a same-length second operand.
    Power = 11,
    /// Explicit NumPy binary32 AVX2/FMA source-loop semantics.
    LnFma32 = 12,
    /// System sine, with independent argument reduction.
    Sin = 13,
    /// System cosine, with independent argument reduction.
    Cos = 14,
    /// Scalar addition with the system C evaluation order.
    Add = 15,
    /// Scalar subtraction with the system C evaluation order.
    Subtract = 16,
    /// Scalar multiplication with the system C evaluation order.
    Multiply = 17,
}
/// Checked runtime boundary errors; no uninitialized result is exposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    /// Output or second operand length differs from the first operand length.
    Length,
    /// A binary operand is absent, or a unary operation received a second operand.
    Operand,
    /// Defensive native declaration validation failed.
    Declaration,
    /// The platform could not clear an explicit object-loop status boundary.
    ClearStatus,
    /// The platform could not save/hold the floating environment.
    SaveEnvironment,
    /// The platform reported an environment restoration failure.
    RestoreEnvironment,
    /// A native ABI response was outside its specified status enumeration.
    NativeStatus,
}
impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Length => "numeric runtime slice lengths differ",
            Self::Operand => "numeric runtime operand arity differs",
            Self::Declaration => "invalid native numeric declaration",
            Self::ClearStatus => "cannot clear object-operation floating status",
            Self::SaveEnvironment => "cannot save the floating environment",
            Self::RestoreEnvironment => "cannot restore the floating environment",
            Self::NativeStatus => "invalid native numeric status",
        })
    }
}
impl std::error::Error for RuntimeError {}
/// Aggregate NumPy-compatible bits: divide=1, overflow=2, underflow=4, invalid=8.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status(u8);
impl Status {
    /// Raw status bits from the single batch evaluation.
    pub const fn bits(self) -> u8 {
        self.0
    }
}
/// Evaluate a batch into caller-owned f64 storage, preserving its floating environment.
pub fn evaluate_f64(
    operation: Operation,
    left: &[f64],
    right: Option<&[f64]>,
    output: &mut [f64],
) -> Result<Status, RuntimeError> {
    if matches!(operation, Operation::LnFma32) {
        return Err(RuntimeError::Declaration);
    }
    ffi::evaluate_f64(operation, left, right, output)
}
/// Evaluate a batch into caller-owned f32 storage, preserving its floating environment.
pub fn evaluate_f32(
    operation: Operation,
    left: &[f32],
    right: Option<&[f32]>,
    output: &mut [f32],
) -> Result<Status, RuntimeError> {
    ffi::evaluate_f32(operation, left, right, output)
}

/// Evaluate each binary32 fused multiply-add once with scoped floating status.
pub fn evaluate_fma_f32(
    left: &[f32],
    right: &[f32],
    addend: &[f32],
    output: &mut [f32],
) -> Result<Status, RuntimeError> {
    ffi::evaluate_fma_f32(left, right, addend, output)
}

/// Evaluate each binary64 fused multiply-add once with scoped floating status.
pub fn evaluate_fma_f64(
    left: &[f64],
    right: &[f64],
    addend: &[f64],
    output: &mut [f64],
) -> Result<Status, RuntimeError> {
    ffi::evaluate_fma_f64(left, right, addend, output)
}

#[cfg(test)]
mod tests;

/// Test-only whole-adapter environment verification with synchronous execution.
/// Restores the caller's environment before propagating a captured Rust panic.
/// Modes select four rounding modes, with zero or divide-by-zero pending flags.
#[cfg(feature = "test-hooks")]
pub fn verify_environment<F: FnOnce()>(mode: u8, action: F) -> i32 {
    ffi::verify_closure(mode, action)
}

#[cfg(test)]
mod fma_tests;

#[cfg(test)]
mod numpy_log_tests;
