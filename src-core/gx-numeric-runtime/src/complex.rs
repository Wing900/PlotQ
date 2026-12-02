//! Explicit complex logarithm implementations; source-loop acceptance is separate.
use crate::{RuntimeError, Status};
/// Select an implementation explicitly; no automatic fallback occurs.
#[derive(Clone, Copy, Debug)]
#[repr(u32)]
pub enum Implementation {
    /// Platform C99 complex logarithm, independently probed.
    System = 0,
    /// NumPy 2.5.4 fallback formula and operation order, independently probed.
    Source = 1,
}
/// Execute system binary64 complex logarithms once with scoped status.
pub fn log_f64(
    implementation: Implementation,
    input: &[[f64; 2]],
    output: &mut [[f64; 2]],
) -> Result<Status, RuntimeError> {
    crate::complex_ffi::log_f64(implementation, input, output)
}
/// Execute system binary32 complex logarithms once with scoped status.
pub fn log_f32(
    implementation: Implementation,
    input: &[[f32; 2]],
    output: &mut [[f32; 2]],
) -> Result<Status, RuntimeError> {
    crate::complex_ffi::log_f32(implementation, input, output)
}
