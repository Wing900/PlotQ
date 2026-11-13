//! The single SHA-256 helper used by the comparator.
//!
//! Only identity digests are recomputed here: the product manifest digest and
//! the executable correlation digest. The adapter uses the same primitive, so
//! the workspace carries one hash implementation, not two.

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
