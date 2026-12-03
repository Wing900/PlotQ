//! Pinned complex array power with one native evaluation and scoped IEEE status.
use crate::{RuntimeError, Status};

/// Execute binary32 complex powers with the pinned source's integer shortcuts.
pub fn power_f32(
    input: &[[f32; 2]],
    exponent: &[[f32; 2]],
    output: &mut [[f32; 2]],
) -> Result<Status, RuntimeError> {
    crate::complex_power_ffi::power_f32(input, exponent, output)
}
/// Execute binary64 complex powers with the pinned source's integer shortcuts.
pub fn power_f64(
    input: &[[f64; 2]],
    exponent: &[[f64; 2]],
    output: &mut [[f64; 2]],
) -> Result<Status, RuntimeError> {
    crate::complex_power_ffi::power_f64(input, exponent, output)
}
