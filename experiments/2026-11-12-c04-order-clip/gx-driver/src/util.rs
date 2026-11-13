//! Small file and encoding helpers. Every write is create-new.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use sha2::{Digest, Sha256};
use tiny_skia::{IntSize, Pixmap};

/// Result alias for the helpers.
pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Lowercase hex SHA-256 of a byte slice.
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Write a file that must not exist yet, creating parent directories.
///
/// # Errors
///
/// Returns the I/O error, including `AlreadyExists`, so a second run into the
/// same directory cannot overwrite earlier evidence.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    Ok(())
}

/// Pretty-print a JSON value into a create-new file.
///
/// # Errors
///
/// Returns a serialization or I/O error.
pub fn write_json(path: &Path, value: &serde_json::Value) -> Result<()> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    write_new(path, &bytes)
}

/// Encode tightly packed RGBA8 rows as a PNG.
///
/// # Errors
///
/// Rejects a size or buffer length that does not form an image.
pub fn encode_png(rgba: Vec<u8>, width: u32, height: u32) -> Result<Vec<u8>> {
    let size = IntSize::from_wh(width, height).ok_or("invalid image size")?;
    let pixmap = Pixmap::from_vec(rgba, size).ok_or("invalid RGBA image data")?;
    Ok(pixmap.encode_png()?)
}
