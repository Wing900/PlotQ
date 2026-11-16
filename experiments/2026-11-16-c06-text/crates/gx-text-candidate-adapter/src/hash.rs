//! The single SHA-256 helper used by the adapter.
//!
//! Digests here record content; they never gate a security decision. The
//! implementation is `sha2`, already used by the product workspace, so the
//! adapter keeps no second hash primitive of its own.

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

/// Lowercase hex SHA-256 of `bytes`.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
