//! The only unsafe boundary: checked Rust slices call the owned C batch ABI.
#![allow(unsafe_code)]
use crate::{Operation, RuntimeError, Status};
unsafe extern "C" {
    fn gx_numeric_fma_f64(
        left: *const f64,
        right: *const f64,
        addend: *const f64,
        count: usize,
        output: *mut f64,
        flags: *mut u32,
    ) -> i32;
    fn gx_numeric_fma_f32(
        left: *const f32,
        right: *const f32,
        addend: *const f32,
        count: usize,
        output: *mut f32,
        flags: *mut u32,
    ) -> i32;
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
    if matches!(
        operation,
        Operation::Power | Operation::Add | Operation::Subtract | Operation::Multiply
    ) != right.is_some()
    {
        return Err(RuntimeError::Operand);
    }
    Ok(())
}
pub(crate) fn response(code: i32, flags: u32) -> Result<Status, RuntimeError> {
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

macro_rules! ternary {
    ($name:ident,$native:ident,$ty:ty) => {
        pub(crate) fn $name(
            left: &[$ty],
            right: &[$ty],
            addend: &[$ty],
            output: &mut [$ty],
        ) -> Result<Status, RuntimeError> {
            if left.len() != right.len() || left.len() != addend.len() || left.len() != output.len()
            {
                return Err(RuntimeError::Length);
            }
            let mut flags = 0_u32;
            // SAFETY: all four initialized slices have equal lengths, output is
            // uniquely borrowed, and the synchronous C call retains no pointer.
            // The checked C entry never dereferences empty slices and scopes FENV.
            let code = unsafe {
                $native(
                    left.as_ptr(),
                    right.as_ptr(),
                    addend.as_ptr(),
                    left.len(),
                    output.as_mut_ptr(),
                    &mut flags,
                )
            };
            response(code, flags)
        }
    };
}
ternary!(evaluate_fma_f32, gx_numeric_fma_f32, f32);
ternary!(evaluate_fma_f64, gx_numeric_fma_f64, f64);
#[cfg(all(test, feature = "test-hooks"))]
pub(crate) fn verify_environment(operation: u32, mode: i32) -> i32 {
    // SAFETY: the native probe owns all buffers and restores its test environment
    // before return; no pointers, callbacks or mutable global state are involved.
    unsafe { gx_numeric_test_environment(operation, mode) }
}

#[cfg(feature = "test-hooks")]
pub(crate) fn verify_closure<F: FnOnce()>(mode: u8, action: F) -> i32 {
    use std::{
        ffi::c_void,
        panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    };
    unsafe extern "C" {
        fn gx_numeric_test_closure(
            callback: extern "C" fn(*mut c_void),
            context: *mut c_void,
            mode: i32,
        ) -> i32;
    }
    struct Context<F> {
        action: Option<F>,
        panic: Option<Box<dyn std::any::Any + Send>>,
    }
    extern "C" fn invoke<F: FnOnce()>(opaque: *mut c_void) {
        // SAFETY: verify_closure keeps exactly this Context<F> alive, aligned,
        // uniquely borrowed, and C calls synchronously once without retaining it.
        let context = unsafe { &mut *opaque.cast::<Context<F>>() };
        if let Some(action) = context.action.take() {
            context.panic = catch_unwind(AssertUnwindSafe(action)).err();
        }
    }
    let mut context = Context {
        action: Some(action),
        panic: None,
    };
    // SAFETY: the test-only C harness uses the synchronous trampoline above,
    // owns its fenv_t storage, and restores the environment before returning.
    let status = unsafe {
        gx_numeric_test_closure(
            invoke::<F>,
            std::ptr::from_mut(&mut context).cast(),
            i32::from(mode % 8),
        )
    };
    if let Some(payload) = context.panic {
        resume_unwind(payload);
    }
    status
}
