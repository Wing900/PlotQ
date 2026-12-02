//! The only unsafe boundary: checked Rust slices call the owned C batch ABI.
#![allow(unsafe_code)]
use crate::{Operation, RuntimeError, Status};
unsafe extern "C" {
    fn gx_numeric_f64(
        operation: u32,
        left: *const f64,
        right: *const f64,
        count: usize,
        output: *mut f64,
        flags: *mut u32,
    ) -> i32;
    fn gx_numeric_f32(
        operation: u32,
        left: *const f32,
        right: *const f32,
        count: usize,
        output: *mut f32,
        flags: *mut u32,
    ) -> i32;
    #[cfg(all(test, feature = "test-hooks"))]
    fn gx_numeric_test_environment(operation: u32, mode: i32) -> i32;
}
fn validate(
    operation: Operation,
    left: usize,
    right: Option<usize>,
    output: usize,
) -> Result<(), RuntimeError> {
    if left != output || right.is_some_and(|count| count != left) {
        return Err(RuntimeError::Length);
    }
    if matches!(operation, Operation::Power) != right.is_some() {
        return Err(RuntimeError::Operand);
    }
    Ok(())
}
fn response(code: i32, flags: u32) -> Result<Status, RuntimeError> {
    match code {
        0 if flags & !15 == 0 => Ok(Status(flags as u8)),
        1 => Err(RuntimeError::Declaration),
        2 => Err(RuntimeError::SaveEnvironment),
        3 => Err(RuntimeError::RestoreEnvironment),
        _ => Err(RuntimeError::NativeStatus),
    }
}
macro_rules! batch {
    ($name:ident,$native:ident,$ty:ty) => {
        pub(crate) fn $name(
            operation: Operation,
            left: &[$ty],
            right: Option<&[$ty]>,
            output: &mut [$ty],
        ) -> Result<Status, RuntimeError> {
            validate(operation, left.len(), right.map(<[$ty]>::len), output.len())?;
            let mut flags = 0_u32;
            // SAFETY: validation gives equal initialized lengths, the mutable
            // output cannot alias either input through safe Rust, and all pointers
            // remain live for this non-retaining, callback-free C call. Empty
            // slices are never dereferenced. C initializes flags on every success.
            let code = unsafe {
                $native(
                    operation as u32,
                    left.as_ptr(),
                    right.map_or(std::ptr::null(), <[$ty]>::as_ptr),
                    left.len(),
                    output.as_mut_ptr(),
                    &mut flags,
                )
            };
            response(code, flags)
        }
    };
}
batch!(evaluate_f64, gx_numeric_f64, f64);
batch!(evaluate_f32, gx_numeric_f32, f32);
#[cfg(all(test, feature = "test-hooks"))]
pub(crate) fn verify_environment(operation: u32, mode: i32) -> i32 {
    // SAFETY: the native probe owns all buffers and restores its test environment
    // before return; no pointers, callbacks or mutable global state are involved.
    unsafe { gx_numeric_test_environment(operation, mode) }
}
