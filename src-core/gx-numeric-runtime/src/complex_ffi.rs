//! Checked complex slices reuse the sole runtime environment/status contract.
#![allow(unsafe_code)]
use crate::{RuntimeError, Status};
unsafe extern "C" {
    fn gx_complex_log_f64(
        implementation: u32,
        input: *const [f64; 2],
        count: usize,
        output: *mut [f64; 2],
        flags: *mut u32,
    ) -> i32;
    fn gx_complex_log_f32(
        implementation: u32,
        input: *const [f32; 2],
        count: usize,
        output: *mut [f32; 2],
        flags: *mut u32,
    ) -> i32;
}
pub(crate) fn log_f64(
    implementation: crate::complex::Implementation,
    input: &[[f64; 2]],
    output: &mut [[f64; 2]],
) -> Result<Status, RuntimeError> {
    if input.len() != output.len() {
        return Err(RuntimeError::Length);
    }
    let mut flags = 0;
    // Validated same-length caller-owned slices; no alias or callback crosses C.
    let code = unsafe {
        gx_complex_log_f64(
            implementation as u32,
            input.as_ptr(),
            input.len(),
            output.as_mut_ptr(),
            &mut flags,
        )
    };
    crate::ffi::response(code, flags)
}
pub(crate) fn log_f32(
    implementation: crate::complex::Implementation,
    input: &[[f32; 2]],
    output: &mut [[f32; 2]],
) -> Result<Status, RuntimeError> {
    if input.len() != output.len() {
        return Err(RuntimeError::Length);
    }
    let mut flags = 0;
    // Validated same-length caller-owned slices; no alias or callback crosses C.
    let code = unsafe {
        gx_complex_log_f32(
            implementation as u32,
            input.as_ptr(),
            input.len(),
            output.as_mut_ptr(),
            &mut flags,
        )
    };
    crate::ffi::response(code, flags)
}
