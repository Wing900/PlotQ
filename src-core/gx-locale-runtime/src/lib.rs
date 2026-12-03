//! Owned locale codecs for calendar resource transport; no date arithmetic.
pub mod encoding;
mod encoding_ffi;
mod ffi;

/// Failures from immutable codec creation or text transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocaleError {
    /// This transport adapter is specific to the Windows CRT.
    Platform,
    /// A locale name contains an embedded NUL.
    Name,
    /// Source text contains an embedded NUL and cannot cross the C string boundary.
    Nul,
    /// The CRT does not recognize the supplied locale name.
    Locale,
    /// The source Unicode code point cannot be encoded at this index.
    Encode(usize),
    /// Output size exceeds representable allocation bounds.
    Capacity,
    /// An allocation could not be reserved.
    Allocation,
    /// A native size response violated the declared output capacity.
    Declaration,
}
impl std::fmt::Display for LocaleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "locale transport error: {self:?}")
    }
}
impl std::error::Error for LocaleError {}

/// Immutable CRT locale handle; creation never changes the process locale.
pub struct Locale(ffi::Locale);
impl Locale {
    /// Own an independent LC_CTYPE table named by a captured locale declaration.
    pub fn new(name: &str) -> Result<Self, LocaleError> {
        ffi::Locale::new(name).map(Self)
    }
    /// Encode Unicode code points with optional DC80..DCFF surrogate escape.
    /// Windows CPython's per-wchar encoder rejects supplementary characters;
    /// unpaired surrogates outside the escape range are also rejected.
    pub fn encode(&self, text: &[u32], surrogate_escape: bool) -> Result<Vec<u8>, LocaleError> {
        self.0.encode(text, surrogate_escape)
    }
    /// Decode a complete output with CPython's Windows whole-string recovery.
    /// A failed strict decode escapes every non-ASCII input byte.
    pub fn decode(&self, text: &[u8]) -> Result<Vec<u32>, LocaleError> {
        self.0.decode(text)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::{Locale, LocaleError};
    use std::collections::HashMap;
    #[test]
    fn encoder_matches_independent_cpython_locale_transport() {
        type Reference = (&'static str, &'static [u32], Result<&'static [u8], usize>);
        let cases: &[Reference] = include!("encode_reference.rs");
        let mut locales = HashMap::new();
        for &(name, text, ref expected) in cases {
            let codec = locales
                .entry(name)
                .or_insert_with(|| Locale::new(name).unwrap_or_else(|e| panic!("{name}: {e}")));
            let actual = codec.encode(text, true);
            match expected {
                Ok(bytes) => assert_eq!(actual.as_deref(), Ok(*bytes), "{name}, {text:?}"),
                Err(index) => {
                    assert_eq!(actual, Err(LocaleError::Encode(*index)), "{name}, {text:?}")
                }
            }
        }
    }
    #[test]
    fn decoder_matches_independent_cpython_whole_output_transport() {
        type Reference = (&'static str, &'static [u8], &'static [u32]);
        let cases: &[Reference] = include!("decode_reference.rs");
        let mut locales = HashMap::new();
        for &(name, text, expected) in cases {
            let codec = locales
                .entry(name)
                .or_insert_with(|| Locale::new(name).unwrap_or_else(|e| panic!("{name}: {e}")));
            assert_eq!(
                codec.decode(text).as_deref(),
                Ok(expected),
                "{name}, {text:?}"
            );
        }
    }

    #[test]
    fn owned_resources_preserve_errno_and_support_concurrent_reads() {
        use std::sync::Arc;
        for value in [0, 42, 1234] {
            assert_eq!(
                crate::ffi::with_errno(value, || {
                    assert!(matches!(Locale::new("\0"), Err(LocaleError::Name)));
                    assert!(matches!(
                        Locale::new("gx_unknown_locale_8307"),
                        Err(LocaleError::Locale)
                    ));
                    let codec = Arc::new(Locale::new("C").unwrap_or_else(|e| panic!("{e}")));
                    assert_eq!(codec.encode(&[0x4e2d], false), Err(LocaleError::Encode(0)));
                    let mut threads = Vec::new();
                    for _ in 0..4 {
                        let codec = Arc::clone(&codec);
                        threads.push(std::thread::spawn(move || {
                            for _ in 0..100 {
                                assert_eq!(
                                    codec.encode(&[65, 66, 67], false).as_deref(),
                                    Ok(b"ABC".as_slice())
                                );
                                assert_eq!(
                                    codec.decode(&[65, 0xff]).as_deref(),
                                    Ok([65, 255].as_slice())
                                );
                            }
                        }));
                    }
                    for thread in threads {
                        thread
                            .join()
                            .unwrap_or_else(|_| panic!("codec reader failed"));
                    }
                }),
                value
            );
        }
    }

    #[test]
    fn nul_precedes_encoding_failures_at_the_transport_boundary() {
        let codec = Locale::new("C").unwrap_or_else(|e| panic!("{e}"));
        for text in [
            vec![0],
            vec![65, 0, 66],
            vec![65, 0, 0x1f600],
            vec![65, 0, 0xd800],
        ] {
            assert_eq!(codec.encode(&text, true), Err(LocaleError::Nul));
        }
        for text in [b"\0".as_slice(), b"A\0B".as_slice(), b"\xff\0".as_slice()] {
            assert_eq!(codec.decode(text), Err(LocaleError::Nul));
        }
    }
}
