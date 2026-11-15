//! Export boundary: stored final bytes to straight RGBA8.
//!
//! The conversion follows the target's [`ColorRepresentation`]. A straight
//! target is validated and copied: dividing by alpha a second time would
//! brighten every partially covered pixel. A premultiplied target is divided by
//! alpha exactly once here, which is the single boundary that owns that
//! operation.
//!
//! Both modes zero the RGB of a fully transparent pixel, whose colour carries
//! no information.
//!
//! This module converts bytes. It creates no staging buffer, maps no memory
//! and waits for no GPU work; the caller's explicit readback owns all of that.

use super::contract::{ColorRepresentation, FinalColorTarget};

/// How the stored bytes must be interpreted on export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportMode {
    /// Encoded straight bytes.
    FinalStraightEncoded,
    /// Encoded premultiplied bytes, which are divided by alpha once.
    PremultipliedEncoded,
}

impl ExportMode {
    /// The mode that matches how the target stores its alpha channel.
    pub const fn for_representation(representation: ColorRepresentation) -> Self {
        match representation {
            ColorRepresentation::StraightEncoded => Self::FinalStraightEncoded,
            ColorRepresentation::PremultipliedEncoded => Self::PremultipliedEncoded,
        }
    }
}

/// Export conversion failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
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
}

impl std::fmt::Display for OutputError {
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
        }
    }
}

impl std::error::Error for OutputError {}

/// Convert one tightly packed final image to straight RGBA8.
///
/// [`ExportMode::FinalStraightEncoded`] validates the length, zeroes the RGB of
/// every fully transparent pixel and returns the bytes. The alpha byte is never
/// changed, so an opaque frame round-trips byte for byte.
///
/// # Errors
///
/// [`OutputError::InvalidSize`], [`OutputError::SizeOverflow`] and
/// [`OutputError::LengthMismatch`] for malformed input.
pub fn straight_rgba(
    target: FinalColorTarget,
    stored: &[u8],
    mode: ExportMode,
) -> Result<Vec<u8>, OutputError> {
    if target.width() == 0 || target.height() == 0 {
        return Err(OutputError::InvalidSize);
    }
    let expected = usize::try_from(target.rgba_bytes()).map_err(|_| OutputError::SizeOverflow {
        width: target.width(),
        height: target.height(),
    })?;
    if stored.len() != expected {
        return Err(OutputError::LengthMismatch {
            expected,
            actual: stored.len(),
        });
    }
    let mut straight = stored.to_vec();
    match mode {
        ExportMode::FinalStraightEncoded => {
            for pixel in straight.as_chunks_mut::<4>().0 {
                if pixel[3] == 0 {
                    pixel[0] = 0;
                    pixel[1] = 0;
                    pixel[2] = 0;
                }
            }
        }
        ExportMode::PremultipliedEncoded => {
            for pixel in straight.as_chunks_mut::<4>().0 {
                demultiply_encoded(pixel);
            }
        }
    }
    Ok(straight)
}

/// Convert one stored texel, without allocating an image.
///
/// # Errors
///
/// [`OutputError::InvalidSize`] when the target has no pixels.
pub fn straight_texel(
    target: FinalColorTarget,
    stored: [u8; 4],
    mode: ExportMode,
) -> Result<[u8; 4], OutputError> {
    if target.width() == 0 || target.height() == 0 {
        return Err(OutputError::InvalidSize);
    }
    let mut pixel = stored;
    match mode {
        ExportMode::FinalStraightEncoded => {
            if pixel[3] == 0 {
                pixel[0] = 0;
                pixel[1] = 0;
                pixel[2] = 0;
            }
        }
        ExportMode::PremultipliedEncoded => demultiply_encoded(&mut pixel),
    }
    Ok(pixel)
}

/// Divide one premultiplied encoded texel by its alpha.
///
/// Only [`ExportMode::PremultipliedEncoded`] reaches this. A zero alpha becomes
/// `(0, 0, 0, 0)`, the straight value that carries no colour.
fn demultiply_encoded(pixel: &mut [u8; 4]) {
    if pixel[3] == 0 {
        *pixel = [0, 0, 0, 0];
        return;
    }
    let alpha = f32::from(pixel[3]);
    for channel in &mut pixel[..3] {
        let value = f32::from(*channel) * 255.0 / alpha + 0.5;
        *channel = value.floor().clamp(0.0, 255.0) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::{ExportMode, OutputError, straight_rgba, straight_texel};
    use crate::render::core::target::contract::{ColorRepresentation, FinalColorTarget};

    #[test]
    fn an_opaque_image_round_trips_byte_for_byte() {
        let target = FinalColorTarget::new(2, 1);
        let stored = [10_u8, 20, 30, 255, 40, 50, 60, 255];
        let exported = straight_rgba(target, &stored, ExportMode::FinalStraightEncoded);
        assert_eq!(exported.ok(), Some(stored.to_vec()));
    }

    #[test]
    fn a_zero_alpha_pixel_loses_its_colour() {
        let target = FinalColorTarget::new(1, 1);
        let stored = [200_u8, 100, 50, 0];
        let exported = straight_rgba(target, &stored, ExportMode::FinalStraightEncoded);
        assert_eq!(exported.ok(), Some(vec![0, 0, 0, 0]));
    }

    #[test]
    fn a_partial_alpha_pixel_is_not_divided_again() {
        let target = FinalColorTarget::new(1, 1);
        let stored = [255_u8, 0, 0, 128];
        let exported = straight_texel(target, stored, ExportMode::FinalStraightEncoded);
        assert_eq!(exported.ok(), Some(stored));
    }

    #[test]
    fn the_premultiplied_mode_divides_once() {
        let target = FinalColorTarget::new(1, 1);
        let stored = [128_u8, 0, 0, 128];
        let exported = straight_texel(target, stored, ExportMode::PremultipliedEncoded);
        assert_eq!(exported.ok(), Some([255, 0, 0, 128]));
    }

    #[test]
    fn a_straight_target_exports_in_the_straight_mode() {
        assert_eq!(
            ExportMode::for_representation(ColorRepresentation::StraightEncoded),
            ExportMode::FinalStraightEncoded
        );
    }

    #[test]
    fn a_premultiplied_target_exports_in_the_premultiplied_mode() {
        assert_eq!(
            ExportMode::for_representation(ColorRepresentation::PremultipliedEncoded),
            ExportMode::PremultipliedEncoded
        );
    }

    #[test]
    fn a_target_exports_with_its_own_representation() {
        let target =
            FinalColorTarget::with_representation(1, 1, ColorRepresentation::PremultipliedEncoded);
        let mode = ExportMode::for_representation(target.representation());
        let exported = straight_texel(target, [64, 0, 0, 128], mode);
        assert_eq!(exported.ok(), Some([128, 0, 0, 128]));
    }

    #[test]
    fn a_malformed_length_is_rejected() {
        let target = FinalColorTarget::new(2, 2);
        let error = match straight_rgba(target, &[0, 0, 0, 255], ExportMode::FinalStraightEncoded) {
            Err(error) => error,
            Ok(_) => panic!("four bytes cannot describe a 2x2 image"),
        };
        assert_eq!(
            error,
            OutputError::LengthMismatch {
                expected: 16,
                actual: 4
            }
        );
    }

    #[test]
    fn a_zero_sized_target_is_rejected() {
        let target = FinalColorTarget::new(0, 4);
        assert_eq!(
            straight_rgba(target, &[], ExportMode::FinalStraightEncoded),
            Err(OutputError::InvalidSize)
        );
    }
}
