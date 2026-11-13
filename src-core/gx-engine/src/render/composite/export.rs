//! Explicit scene export: encoded storage to straight RGBA8.
//!
//! The scene target is `Rgba8Unorm` and stores **encoded** values. Its alpha
//! channel determines the storage contract:
//!
//! | background | stored values | export operation |
//! |---|---|---|
//! | opaque (`a == 255`) | straight encoded | copy, verify alpha |
//! | transparent (`a < 255`) | premultiplied encoded | divide by alpha in the encoded domain |
//!
//! The transparent divide is only valid because the stored value is encoded
//! premultiplied. A linear-light premultiplied value must be divided before it
//! is encoded; [`super::linear_premultiplied_trap`] is the regression fixture
//! for that distinction. This module never accepts a linear buffer.
//!
//! Alpha zero produces `(0, 0, 0, 0)`, the only straight value that carries no
//! colour information. The readback itself stays in the caller's explicit
//! path: this module converts bytes, it does not create a staging buffer, map
//! memory or wait for the GPU.

use super::blend::{Srgba8, demultiply_encoded_row};
use super::layer::Background;

/// How the scene bytes were stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneExportMode {
    /// Opaque background: straight encoded bytes, alpha must be 255.
    OpaqueStraight,
    /// Transparent background: premultiplied encoded bytes.
    TransparentPremultipliedEncoded,
}

impl SceneExportMode {
    /// Storage mode implied by the frame background.
    pub fn for_background(background: Background) -> Self {
        if background.is_transparent() {
            Self::TransparentPremultipliedEncoded
        } else {
            Self::OpaqueStraight
        }
    }
}

/// Export conversion failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// Width or height is zero.
    InvalidSize,
    /// `width * height * 4` overflowed `usize`.
    SizeOverflow {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
    },
    /// The byte slice is not exactly one tightly packed RGBA8 image.
    LengthMismatch {
        /// Required byte count.
        expected: usize,
        /// Supplied byte count.
        actual: usize,
    },
    /// An opaque scene pixel did not have alpha 255.
    OpaqueAlpha {
        /// Pixel index in row-major order.
        pixel: u64,
        /// Stored alpha byte.
        alpha: u8,
    },
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSize => write!(f, "export width and height must be positive"),
            Self::SizeOverflow { width, height } => {
                write!(f, "export image {width}x{height} overflows the byte count")
            }
            Self::LengthMismatch { expected, actual } => write!(
                f,
                "export needs {expected} tightly packed RGBA bytes, got {actual}"
            ),
            Self::OpaqueAlpha { pixel, alpha } => write!(
                f,
                "opaque export pixel {pixel} has alpha {alpha}; the frame was stored premultiplied"
            ),
        }
    }
}

impl std::error::Error for ExportError {}

/// Convert one tightly packed encoded scene image to straight RGBA8.
///
/// `encoded_rgba` must contain exactly `width * height * 4` bytes with no row
/// padding, which is what an explicit readback produces after stripping the
/// 256-byte copy alignment. The returned buffer is a new, tightly packed image.
///
/// # Errors
///
/// [`ExportError::InvalidSize`], [`ExportError::SizeOverflow`] and
/// [`ExportError::LengthMismatch`] for malformed input,
/// [`ExportError::OpaqueAlpha`] when [`SceneExportMode::OpaqueStraight`] is used
/// on a premultiplied transparent frame.
pub fn export_straight_rgba(
    width: u32,
    height: u32,
    encoded_rgba: &[u8],
    mode: SceneExportMode,
) -> Result<Vec<u8>, ExportError> {
    if width == 0 || height == 0 {
        return Err(ExportError::InvalidSize);
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(ExportError::SizeOverflow { width, height })?;
    if encoded_rgba.len() != expected {
        return Err(ExportError::LengthMismatch {
            expected,
            actual: encoded_rgba.len(),
        });
    }
    let mut straight = encoded_rgba.to_vec();
    match mode {
        SceneExportMode::OpaqueStraight => {
            for (pixel, chunk) in straight.as_chunks::<4>().0.iter().enumerate() {
                if chunk[3] != 255 {
                    return Err(ExportError::OpaqueAlpha {
                        pixel: pixel as u64,
                        alpha: chunk[3],
                    });
                }
            }
        }
        SceneExportMode::TransparentPremultipliedEncoded => {
            demultiply_encoded_row(&mut straight);
        }
    }
    Ok(straight)
}

/// One straight pixel, used by the tests and by callers that convert a single
/// texel without allocating an image.
pub fn straight_pixel(stored: Srgba8, mode: SceneExportMode) -> Result<Srgba8, ExportError> {
    let mut row = [stored.r, stored.g, stored.b, stored.a];
    match mode {
        SceneExportMode::OpaqueStraight => {
            if stored.a != 255 {
                return Err(ExportError::OpaqueAlpha {
                    pixel: 0,
                    alpha: stored.a,
                });
            }
        }
        SceneExportMode::TransparentPremultipliedEncoded => {
            demultiply_encoded_row(&mut row);
        }
    }
    Ok(Srgba8 {
        r: row[0],
        g: row[1],
        b: row[2],
        a: row[3],
    })
}

#[cfg(test)]
mod tests {
    use super::super::blend::Srgba8;
    use super::super::layer::Background;
    use super::{ExportError, SceneExportMode, export_straight_rgba, straight_pixel};

    #[test]
    fn opaque_export_is_identity_and_rejects_premultiplied_bytes() {
        let image = [10_u8, 20, 30, 255, 40, 50, 60, 255];
        let exported = export_straight_rgba(2, 1, &image, SceneExportMode::OpaqueStraight);
        assert_eq!(exported.ok(), Some(image.to_vec()));

        let premultiplied = [10_u8, 20, 30, 128];
        let rejected = export_straight_rgba(1, 1, &premultiplied, SceneExportMode::OpaqueStraight);
        assert_eq!(
            rejected,
            Err(ExportError::OpaqueAlpha {
                pixel: 0,
                alpha: 128
            })
        );
    }

    #[test]
    fn transparent_export_is_the_inverse_of_encoded_premultiply() {
        let straight = Srgba8 {
            r: 255,
            g: 128,
            b: 0,
            a: 128,
        };
        let stored = straight.premultiplied(straight.alpha());
        let image = [stored.r, stored.g, stored.b, stored.a];
        let exported = export_straight_rgba(
            1,
            1,
            &image,
            SceneExportMode::TransparentPremultipliedEncoded,
        );
        assert_eq!(
            exported.ok(),
            Some(vec![straight.r, straight.g, straight.b, straight.a])
        );
    }

    #[test]
    fn zero_alpha_exports_transparent_black() {
        let stored = Srgba8 {
            r: 0,
            g: 0,
            b: 0,
            a: 0,
        };
        let exported = straight_pixel(stored, SceneExportMode::TransparentPremultipliedEncoded);
        assert_eq!(
            exported.ok(),
            Some(Srgba8 {
                r: 0,
                g: 0,
                b: 0,
                a: 0
            })
        );
    }

    #[test]
    fn mode_follows_background_alpha() {
        assert_eq!(
            SceneExportMode::for_background(Background::WHITE),
            SceneExportMode::OpaqueStraight
        );
        assert_eq!(
            SceneExportMode::for_background(Background::TRANSPARENT),
            SceneExportMode::TransparentPremultipliedEncoded
        );
    }

    #[test]
    fn malformed_lengths_and_zero_size_are_rejected() {
        assert_eq!(
            export_straight_rgba(0, 1, &[], SceneExportMode::OpaqueStraight),
            Err(ExportError::InvalidSize)
        );
        assert_eq!(
            export_straight_rgba(1, 1, &[0, 0, 0], SceneExportMode::OpaqueStraight),
            Err(ExportError::LengthMismatch {
                expected: 4,
                actual: 3
            })
        );
    }
}
