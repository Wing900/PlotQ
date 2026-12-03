//! Source object-ufunc status lifecycle across explicit host number callbacks.
use crate::{RuntimeError, Status};
use std::{marker::PhantomData, rc::Rc};

/// A thread-bound source operation. Begin clears only four error status bits.
///
/// Callbacks run after begin returns and before finish is called, entirely outside
/// C. Their rounding/control/errno changes persist. Nested operations see the real
/// current flags. Dropping on callback error or Rust unwind performs no restore or
/// outer diagnostic read, matching a failed source object loop. This differs from
/// the callback-free `scoped_kernel` contract.
///
/// ```compile_fail
/// fn requires_send<T: Send>() {}
/// requires_send::<matplotlib_gx_numeric_runtime::object_status::ObjectOperation>();
/// ```
/// ```compile_fail
/// fn requires_sync<T: Sync>() {}
/// requires_sync::<matplotlib_gx_numeric_runtime::object_status::ObjectOperation>();
/// ```
#[must_use]
pub struct ObjectOperation {
    active: bool,
    thread: PhantomData<Rc<()>>,
}
impl ObjectOperation {
    /// Start a nonempty source loop. Empty loops leave status completely untouched.
    pub fn begin(nonempty: bool) -> Result<Self, RuntimeError> {
        if nonempty {
            crate::object_status_ffi::begin()?;
        }
        Ok(Self {
            active: nonempty,
            thread: PhantomData,
        })
    }
    /// Read successful loop status without clearing flags or restoring user state.
    /// Call only after successful completion; callback failures simply drop the token.
    pub fn finish(self) -> Result<Status, RuntimeError> {
        if self.active {
            crate::object_status_ffi::finish()
        } else {
            Ok(Status::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hint::black_box;
    fn invalid() {
        black_box(black_box(-1_f64).sqrt());
    }
    fn divide() {
        black_box(black_box(1_f64) / black_box(0_f64));
    }
    fn begin(active: bool) -> ObjectOperation {
        ObjectOperation::begin(active).unwrap_or_else(|e| panic!("begin: {e}"))
    }
    fn flags(token: ObjectOperation) -> u8 {
        token
            .finish()
            .unwrap_or_else(|e| panic!("finish: {e}"))
            .bits()
    }
    #[test]
    fn empty_nested_and_unwind_keep_source_status_lifetime() {
        crate::scoped_kernel::run(|| {
            let outer = begin(true);
            invalid();
            assert_eq!(flags(begin(false)), 0);
            assert_eq!(flags(outer), 8);
            let outer = begin(true);
            invalid();
            let inner = begin(true);
            divide();
            assert_eq!(flags(inner), 1);
            assert_eq!(flags(outer), 1);
            let outer = begin(true);
            let result = std::panic::catch_unwind(|| {
                let _token = begin(true);
                invalid();
                panic!("explicit callback panic");
            });
            assert!(result.is_err());
            assert_eq!(flags(outer), 8);
        })
        .unwrap_or_else(|e| panic!("test scope: {e}"));
    }
}
