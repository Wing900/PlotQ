//! Errors raised by the T3 text overlay.

use std::fmt;

/// Failure of the reference text path.
#[derive(Debug, Clone, PartialEq)]
pub enum TextRenderError {
    /// The requested overlay has no text areas.
    EmptyOverlay,
    /// A `TextArea` was placed outside the target.
    OutsideTarget {
        /// Left edge in glyphon pixels.
        left: i32,
        /// Top edge in glyphon pixels.
        top: i32,
    },
    /// The stock renderer rejected the prepared areas.
    Prepare(String),
    /// The stock renderer rejected the encoded pass.
    Render(String),
    /// The overlay was used before its resources were created.
    NotInitialized,
    /// The overlay size does not match the renderer target.
    SizeMismatch {
        /// Overlay width in pixels.
        overlay: u32,
        /// Target width in pixels.
        target: u32,
    },
    /// The batch contains a label with non-zero rotation, which the first
    /// version does not support.
    UnsupportedRotation {
        /// Rotation in degrees that was requested.
        degrees: f64,
    },
    /// Per-label clipping has not been encoded into the glyphon area yet.
    UnsupportedClip,
}

impl fmt::Display for TextRenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyOverlay => write!(f, "text overlay has no areas"),
            Self::OutsideTarget { left, top } => {
                write!(f, "text area at ({left}, {top}) lies outside the target")
            }
            Self::Prepare(reason) => write!(f, "glyphon prepare failed: {reason}"),
            Self::Render(reason) => write!(f, "glyphon render failed: {reason}"),
            Self::NotInitialized => write!(f, "text overlay resources are not initialized"),
            Self::SizeMismatch { overlay, target } => {
                write!(
                    f,
                    "overlay width {overlay} does not match target width {target}"
                )
            }
            Self::UnsupportedRotation { degrees } => {
                write!(
                    f,
                    "rotation {degrees}° is not supported in the first version"
                )
            }
            Self::UnsupportedClip => write!(f, "per-label text clipping is not supported"),
        }
    }
}

impl std::error::Error for TextRenderError {}
