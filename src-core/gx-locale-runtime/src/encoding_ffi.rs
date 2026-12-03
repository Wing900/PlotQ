//! Bounded Win32 transcoding; every pointer borrow ends inside its call.
#![allow(unsafe_code)]
use crate::LocaleError;

#[cfg(windows)]
mod windows {
    use super::LocaleError;
    use std::ffi::c_char;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetACP() -> u32;
        fn IsValidCodePage(code_page: u32) -> i32;
        fn GetLastError() -> u32;
        fn SetLastError(code: u32);
        fn MultiByteToWideChar(
            code_page: u32,
            flags: u32,
            input: *const c_char,
            input_len: i32,
            output: *mut u16,
            capacity: i32,
        ) -> i32;
        fn WideCharToMultiByte(
            code_page: u32,
            flags: u32,
            input: *const u16,
            input_len: i32,
            output: *mut c_char,
            capacity: i32,
            default_char: *const c_char,
            used_default: *mut i32,
        ) -> i32;
    }
    struct LastError(u32);
    impl LastError {
        fn save() -> Self {
            // SAFETY: reads thread-local scalar state, with no pointers.
            Self(unsafe { GetLastError() })
        }
    }
    impl Drop for LastError {
        fn drop(&mut self) {
            // SAFETY: restores thread-local scalar state, with no pointers.
            unsafe {
                SetLastError(self.0);
            }
        }
    }
    #[cfg(test)]
    pub(crate) fn with_last_error(value: u32, action: impl FnOnce()) -> u32 {
        let _restore = LastError::save();
        // SAFETY: setting and reading thread-local scalar state.
        unsafe {
            SetLastError(value);
        }
        action();
        // SAFETY: scalar state access with no pointers.
        unsafe { GetLastError() }
    }
    pub(crate) fn resolve(code_page: u32) -> Result<u32, LocaleError> {
        let _restore = LastError::save();
        // SAFETY: scalar-only Win32 code-page metadata access.
        let resolved = if code_page == 0 {
            unsafe { GetACP() }
        } else {
            code_page
        };
        // SAFETY: validation of a scalar code-page identifier.
        if unsafe { IsValidCodePage(resolved) } == 0 {
            return Err(LocaleError::Locale);
        }
        Ok(resolved)
    }
    pub(crate) fn canonical_bytes(
        code_page: u32,
        text: &[u8],
    ) -> Result<Option<Vec<u8>>, LocaleError> {
        if text.contains(&0) {
            return Err(LocaleError::Nul);
        }
        if text.is_empty() {
            return Ok(Some(Vec::new()));
        }
        let count = i32::try_from(text.len()).map_err(|_| LocaleError::Capacity)?;
        let _restore = LastError::save();
        let flags = if code_page == 65001 { 8 } else { 1 | 8 };
        // SAFETY: text is readable for count bytes; null output requests size only.
        let needed = unsafe {
            MultiByteToWideChar(
                code_page,
                flags,
                text.as_ptr().cast(),
                count,
                std::ptr::null_mut(),
                0,
            )
        };
        if needed == 0 {
            return Ok(None);
        }
        let mut wide = Vec::new();
        wide.try_reserve_exact(needed as usize)
            .map_err(|_| LocaleError::Allocation)?;
        wide.resize(needed as usize, 0_u16);
        // SAFETY: exact live input and output extents were checked above.
        let actual = unsafe {
            MultiByteToWideChar(
                code_page,
                flags,
                text.as_ptr().cast(),
                count,
                wide.as_mut_ptr(),
                needed,
            )
        };
        if actual != needed {
            return Err(LocaleError::Declaration);
        }
        // SAFETY: wide is readable for needed units; null output requests size only.
        let output_len = unsafe {
            WideCharToMultiByte(
                code_page,
                0,
                wide.as_ptr(),
                needed,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        if output_len == 0 {
            return Err(LocaleError::Declaration);
        }
        let mut output = Vec::new();
        output
            .try_reserve_exact(output_len as usize)
            .map_err(|_| LocaleError::Allocation)?;
        output.resize(output_len as usize, 0_u8);
        // SAFETY: exact live extents; default-character pointers are optional nulls.
        let actual = unsafe {
            WideCharToMultiByte(
                code_page,
                0,
                wide.as_ptr(),
                needed,
                output.as_mut_ptr().cast(),
                output_len,
                std::ptr::null(),
                std::ptr::null_mut(),
            )
        };
        if actual != output_len {
            return Err(LocaleError::Declaration);
        }
        Ok(Some(output))
    }
}
#[cfg(all(test, windows))]
pub(super) use windows::with_last_error;
#[cfg(windows)]
pub(super) use windows::{canonical_bytes, resolve};
#[cfg(not(windows))]
pub(super) fn resolve(_: u32) -> Result<u32, LocaleError> {
    Err(LocaleError::Platform)
}
#[cfg(not(windows))]
pub(super) fn canonical_bytes(_: u32, _: &[u8]) -> Result<Option<Vec<u8>>, LocaleError> {
    Err(LocaleError::Platform)
}
