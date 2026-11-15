//! Small file and encoding helpers. Every write is create-new.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use sha2::{Digest, Sha256};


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
    // Write the buffer through the `png` crate so the file holds exactly the
    // bytes the caller passed. tiny-skia's `Pixmap` assumes premultiplied
    // pixels and unpremultiplies on encode, which would silently rewrite a
    // premultiplied depth store and hide the real values.
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&rgba)?;
    }
    Ok(out)
}
