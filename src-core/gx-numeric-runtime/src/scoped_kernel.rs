//! Synchronous pure-Rust kernel protection through the shared C environment scope.
#![allow(unsafe_code)]
use crate::{RuntimeError, Status};
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
};

unsafe extern "C" {
    fn gx_numeric_scoped_kernel(
        kernel: extern "C" fn(*mut c_void),
        opaque: *mut c_void,
        flags: *mut u32,
    ) -> i32;
}

/// Execute a pure native kernel while restoring caller FENV and errno.
///
/// The closure must not dispatch Python or other user callbacks. It runs once
/// synchronously; nested native scopes are supported. Rust panics are caught
/// before returning through C and resumed only after the C scope restores state.
pub fn run<F: FnOnce() -> R, R>(kernel: F) -> Result<(R, Status), RuntimeError> {
    struct Context<F, R> {
        kernel: Option<F>,
        output: Option<R>,
        panic: Option<Box<dyn std::any::Any + Send>>,
    }
    extern "C" fn invoke<F: FnOnce() -> R, R>(opaque: *mut c_void) {
        // SAFETY: run owns this aligned Context for the synchronous call;
        // C invokes this trampoline once and retains no pointer.
        let context = unsafe { &mut *opaque.cast::<Context<F, R>>() };
        if let Some(kernel) = context.kernel.take() {
            match catch_unwind(AssertUnwindSafe(kernel)) {
                Ok(output) => context.output = Some(output),
                Err(payload) => context.panic = Some(payload),
            }
        }
    }
    let mut context = Context {
        kernel: Some(kernel),
        output: None,
        panic: None,
    };
    let mut flags = 0;
    // SAFETY: the C guard owns fenv_t storage and calls synchronously with the
    // live Context. invoke catches Rust unwinding before returning through C.
    let code = unsafe {
        gx_numeric_scoped_kernel(
            invoke::<F, R>,
            std::ptr::from_mut(&mut context).cast(),
            &mut flags,
        )
    };
    if let Some(payload) = context.panic {
        resume_unwind(payload);
    }
    let status = crate::ffi::response(code, flags)?;
    Ok((context.output.ok_or(RuntimeError::Declaration)?, status))
}

#[cfg(all(test, feature = "test-hooks"))]
mod tests {
    use super::*;
    use std::{hint::black_box, sync::Arc};

    fn divide() -> f64 {
        black_box(1_f64) / black_box(0_f64)
    }

    #[test]
    fn normal_nested_and_unwinding_kernels_restore_every_environment_mode() {
        for mode in 0..8 {
            let status = crate::verify_environment(mode, || {
                let (number, flags) = run(divide).unwrap_or_else(|e| panic!("{e:?}"));
                assert!(number.is_infinite());
                assert_eq!(flags.bits(), 1);
                let (nested, outer) = run(|| run(divide)).unwrap_or_else(|e| panic!("{e:?}"));
                assert_eq!(nested.unwrap_or_else(|e| panic!("{e:?}")).1.bits(), 1);
                assert_eq!(outer.bits(), 0);
                let identity = Arc::new(123_i32);
                let marker = identity.clone();
                let panic = catch_unwind(|| {
                    let _ = run(|| {
                        black_box(divide());
                        std::panic::panic_any(marker);
                    });
                })
                .err()
                .unwrap_or_else(|| panic!("kernel panic was lost"));
                let marker = panic
                    .downcast::<Arc<i32>>()
                    .unwrap_or_else(|_| panic!("panic payload changed"));
                assert!(Arc::ptr_eq(&identity, &marker));
            });
            assert_eq!(status, 0, "mode {mode}");
        }
    }
}
