//! The sole unsafe boundary: bounded CRT codec calls on an immutable owned table.
#![allow(unsafe_code)]
#[cfg(not(windows))]
use super::LocaleError;

#[cfg(windows)]
mod windows {
    use crate::LocaleError;
    use std::{
        ffi::{CString, c_char, c_void},
        ptr::NonNull,
    };

    #[link(name = "ucrt")]
    unsafe extern "C" {
        fn _create_locale(category: i32, name: *const c_char) -> *mut c_void;
        fn _free_locale(locale: *mut c_void);
        fn _wcstombs_l(
            out: *mut c_char,
            text: *const u16,
            count: usize,
            locale: *mut c_void,
        ) -> usize;
        fn _mbstowcs_l(
            out: *mut u16,
            text: *const c_char,
            count: usize,
            locale: *mut c_void,
        ) -> usize;
        fn _get_errno(value: *mut i32) -> i32;
        fn _set_errno(value: i32) -> i32;
    }
    struct Errno(i32);
    impl Errno {
        fn save() -> Self {
            let mut value = 0;
            // SAFETY: writable live i32; the CRT accepts every non-null output.
            unsafe {
                _get_errno(&mut value);
            }
            Self(value)
        }
    }
    impl Drop for Errno {
        fn drop(&mut self) {
            // SAFETY: restoring an integer thread-local errno has no pointer inputs.
            unsafe {
                _set_errno(self.0);
            }
        }
    }
    pub(crate) struct Locale(NonNull<c_void>);
    // SAFETY: the owned CRT table is immutable. Only const codec operations use
    // it; its final destruction occurs after Rust shared references have ended.
    unsafe impl Send for Locale {}
    unsafe impl Sync for Locale {}
    impl Locale {
        pub(crate) fn new(name: &str) -> Result<Self, LocaleError> {
            let name = CString::new(name).map_err(|_| LocaleError::Name)?;
            let _errno = Errno::save();
            // SAFETY: LC_CTYPE=2 in the Windows CRT; CString is NUL-terminated
            // and lives through the call. A successful result transfers ownership.
            let table = unsafe { _create_locale(2, name.as_ptr()) };
            NonNull::new(table).map(Self).ok_or(LocaleError::Locale)
        }
        pub(crate) fn encode(&self, text: &[u32], escape: bool) -> Result<Vec<u8>, LocaleError> {
            if text.contains(&0) {
                return Err(LocaleError::Nul);
            }
            let _errno = Errno::save();
            let capacity = text.len().checked_mul(8).ok_or(LocaleError::Capacity)?;
            let mut output = Vec::new();
            output
                .try_reserve_exact(capacity)
                .map_err(|_| LocaleError::Allocation)?;
            for (index, &code) in text.iter().enumerate() {
                if escape && (0xdc80..=0xdcff).contains(&code) {
                    output.push((code - 0xdc00) as u8);
                    continue;
                }
                // CPython's Windows locale encoder processes one wchar_t at
                // a time; supplementary code points fail at the leading unit.
                if code > 0xffff {
                    return Err(LocaleError::Encode(index));
                }
                let Some(character) = char::from_u32(code) else {
                    return Err(LocaleError::Encode(index));
                };
                let mut wide = [0_u16; 3];
                character.encode_utf16(&mut wide[..2]);
                let mut bytes = [0_u8; 8];
                // SAFETY: wide holds one UTF-16 character and a trailing NUL;
                // bytes is writable for the passed count. The locale remains live.
                let count = unsafe {
                    _wcstombs_l(
                        bytes.as_mut_ptr().cast(),
                        wide.as_ptr(),
                        bytes.len(),
                        self.0.as_ptr(),
                    )
                };
                if count == usize::MAX {
                    return Err(LocaleError::Encode(index));
                }
                if count >= bytes.len() {
                    return Err(LocaleError::Declaration);
                }
                output.extend_from_slice(&bytes[..count]);
            }
            Ok(output)
        }
        pub(crate) fn decode(&self, text: &[u8]) -> Result<Vec<u32>, LocaleError> {
            if text.contains(&0) {
                return Err(LocaleError::Nul);
            }
            let _errno = Errno::save();
            let count = text.len().checked_add(1).ok_or(LocaleError::Capacity)?;
            let mut input = Vec::new();
            input
                .try_reserve_exact(count)
                .map_err(|_| LocaleError::Allocation)?;
            input.extend_from_slice(text);
            input.push(0);
            let mut wide = Vec::new();
            wide.try_reserve_exact(count)
                .map_err(|_| LocaleError::Allocation)?;
            wide.resize(count, 0_u16);
            // SAFETY: input is NUL-terminated. At most input.len() wide units
            // fit for any CRT multibyte codepage; the output slice has that size.
            let converted = unsafe {
                _mbstowcs_l(
                    wide.as_mut_ptr(),
                    input.as_ptr().cast(),
                    wide.len(),
                    self.0.as_ptr(),
                )
            };
            let mut output = Vec::new();
            output
                .try_reserve_exact(text.len())
                .map_err(|_| LocaleError::Allocation)?;
            if converted == usize::MAX
                || (converted < wide.len()
                    && wide[..converted]
                        .iter()
                        .any(|v| (0xd800..=0xdfff).contains(v)))
            {
                output.extend(text.iter().map(|&v| {
                    if v < 128 {
                        u32::from(v)
                    } else {
                        0xdc00 + u32::from(v)
                    }
                }));
            } else {
                if converted >= wide.len() {
                    return Err(LocaleError::Declaration);
                }
                output.extend(wide[..converted].iter().map(|&v| u32::from(v)));
            }
            Ok(output)
        }
    }
    impl Drop for Locale {
        fn drop(&mut self) {
            let _errno = Errno::save();
            // SAFETY: this uniquely owned pointer came from _create_locale.
            unsafe {
                _free_locale(self.0.as_ptr());
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn with_errno(value: i32, action: impl FnOnce()) -> i32 {
        let _restore = Errno::save();
        // SAFETY: scalar thread-local errno setter.
        unsafe {
            _set_errno(value);
        }
        action();
        let mut actual = 0;
        // SAFETY: writable, live i32 pointer.
        unsafe {
            _get_errno(&mut actual);
        }
        actual
    }
}
#[cfg(windows)]
pub(super) use windows::Locale;
#[cfg(all(test, windows))]
pub(super) use windows::with_errno;

#[cfg(not(windows))]
pub(super) struct Locale;
#[cfg(not(windows))]
impl Locale {
    pub(super) fn new(_: &str) -> Result<Self, LocaleError> {
        Err(LocaleError::Platform)
    }
    pub(super) fn encode(&self, _: &[u32], _: bool) -> Result<Vec<u8>, LocaleError> {
        Err(LocaleError::Platform)
    }
    pub(super) fn decode(&self, _: &[u8]) -> Result<Vec<u32>, LocaleError> {
        Err(LocaleError::Platform)
    }
}
