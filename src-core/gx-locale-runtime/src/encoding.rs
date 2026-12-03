//! Explicit Windows code-page transport for opaque locale format bytes.
use crate::{LocaleError, encoding_ffi};

/// A resolved immutable code page, separate from the CRT LC_CTYPE codec.
/// Code page zero snapshots the system ANSI code page during construction.
#[derive(Clone, Copy, Debug)]
pub struct Encoding(u32);
impl Encoding {
    /// Validate and resolve a captured LC_TIME code-page declaration.
    pub fn new(code_page: u32) -> Result<Self, LocaleError> {
        encoding_ffi::resolve(code_page).map(Self)
    }
    /// Return the resolved code page; no process state is read after creation.
    pub fn code_page(&self) -> u32 {
        self.0
    }
    /// Convert an entire byte string through UTF-16 and back, as CRT strftime's
    /// narrow adapter does. Invalid input returns None; embedded NUL is rejected.
    /// Calendar formatting and directive interpretation are independent stages.
    pub fn canonical_bytes(&self, text: &[u8]) -> Result<Option<Vec<u8>>, LocaleError> {
        encoding_ffi::canonical_bytes(self.0, text)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn owned_code_pages_preserve_error_state_and_concurrent_reads() {
        for marker in [0, 42, 123456] {
            let status = encoding_ffi::with_last_error(marker, || {
                let utf8 = Encoding::new(65001).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(utf8.canonical_bytes(&[0xff]), Ok(None));
                assert_eq!(utf8.canonical_bytes(b"\0"), Err(LocaleError::Nul));
                assert_eq!(utf8.canonical_bytes(b"A"), Ok(Some(vec![65])));
                assert!(Encoding::new(u32::MAX).is_err());
            });
            assert_eq!(status, marker);
        }
        let mut threads = Vec::new();
        for code_page in [65001, 936, 932, 1252] {
            let encoding = Encoding::new(code_page).unwrap_or_else(|e| panic!("{e}"));
            threads.push(std::thread::spawn(move || {
                for _ in 0..100 {
                    assert_eq!(
                        encoding.canonical_bytes(b"immutable"),
                        Ok(Some(b"immutable".to_vec()))
                    );
                }
            }));
        }
        for thread in threads {
            thread
                .join()
                .unwrap_or_else(|_| panic!("code-page reader failed"));
        }
    }
    #[test]
    fn matches_official_time_format_literal_transport() {
        type Reference = (u32, &'static [u8], Option<&'static [u8]>);
        let cases: &[Reference] = include!("sequence_reference.rs");
        for &(code_page, input, expected) in cases {
            let encoding = Encoding::new(code_page).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(
                encoding
                    .canonical_bytes(input)
                    .as_ref()
                    .map(|v| v.as_deref()),
                Ok(expected),
                "codepage {code_page}, {input:?}"
            );
        }
        let encoding = Encoding::new(0).unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(encoding.code_page(), 0);
        assert_eq!(encoding.canonical_bytes(b"A\0B"), Err(LocaleError::Nul));
        assert!(Encoding::new(u32::MAX).is_err());
    }
}
