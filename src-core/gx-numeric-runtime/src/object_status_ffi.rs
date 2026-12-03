//! Instantaneous object-loop status access; no native scope spans host callbacks.
#![allow(unsafe_code)]
use crate::{RuntimeError, Status};
unsafe extern "C" {
    fn gx_object_status_begin() -> i32;
    fn gx_object_status_finish(flags: *mut u32) -> i32;
}
pub(crate) fn begin() -> Result<(), RuntimeError> {
    // No arguments or retained memory; the call only clears current thread flags.
    if unsafe { gx_object_status_begin() } == 0 {
        Ok(())
    } else {
        Err(RuntimeError::ClearStatus)
    }
}
pub(crate) fn finish() -> Result<Status, RuntimeError> {
    let mut flags = 0;
    // C writes the initialized scalar synchronously and retains no pointer.
    let code = unsafe { gx_object_status_finish(&mut flags) };
    crate::ffi::response(code, flags)
}
