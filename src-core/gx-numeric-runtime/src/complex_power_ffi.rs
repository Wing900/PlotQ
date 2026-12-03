//! Checked complex-power operands; all environment ownership stays in C scope.
#![allow(unsafe_code)]
use crate::{RuntimeError, Status};
unsafe extern "C" {
    fn gx_complex_power_f32(
        input: *const [f32; 2],
        exponent: *const [f32; 2],
        count: usize,
        output: *mut [f32; 2],
        flags: *mut u32,
    ) -> i32;
    fn gx_complex_power_f64(
        input: *const [f64; 2],
        exponent: *const [f64; 2],
        count: usize,
        output: *mut [f64; 2],
        flags: *mut u32,
    ) -> i32;
}
pub(crate) fn power_f32(
    input: &[[f32; 2]],
    exponent: &[[f32; 2]],
    output: &mut [[f32; 2]],
) -> Result<Status, RuntimeError> {
    if input.len() != exponent.len() || input.len() != output.len() {
        return Err(RuntimeError::Length);
    }
    let mut flags = 0;
    // All same-length slices are initialized and Rust excludes mutable aliasing.
    let code = unsafe {
        gx_complex_power_f32(
            input.as_ptr(),
            exponent.as_ptr(),
            input.len(),
            output.as_mut_ptr(),
            &mut flags,
        )
    };
    crate::ffi::response(code, flags)
}
pub(crate) fn power_f64(
    input: &[[f64; 2]],
    exponent: &[[f64; 2]],
    output: &mut [[f64; 2]],
) -> Result<Status, RuntimeError> {
    if input.len() != exponent.len() || input.len() != output.len() {
        return Err(RuntimeError::Length);
    }
    let mut flags = 0;
    // All same-length slices are initialized and Rust excludes mutable aliasing.
    let code = unsafe {
        gx_complex_power_f64(
            input.as_ptr(),
            exponent.as_ptr(),
            input.len(),
            output.as_mut_ptr(),
            &mut flags,
        )
    };
    crate::ffi::response(code, flags)
}
