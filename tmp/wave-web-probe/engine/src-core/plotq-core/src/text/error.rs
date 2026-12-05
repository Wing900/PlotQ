//! Typed failures of the text service.
//!
//! Every failure is explicit. Missing fonts, unreadable files, SHA-256
//! mismatches and unbounded requests return a variant instead of falling back
//! to an OS font or silently skipping a case.

use std::fmt;

/// Failure of the CPU text service.
#[derive(Debug, Clone, PartialEq)]
pub enum TextError {
    /// A manifest entry names a file that does not exist or cannot be read.
    FontUnreadable {
        /// Role name of the entry.
        role: String,
        /// Filesystem path that was attempted.
        path: String,
        /// Operating-system error text.
        reason: String,
    },
    /// A manifest entry's SHA-256 does not match the bytes on disk.
    FontHashMismatch {
        /// Role name of the entry.
        role: String,
        /// Filesystem path that was attempted.
        path: String,
        /// Digest recorded in the manifest.
        expected: String,
        /// Digest computed from the file.
        actual: String,
    },
    /// The manifest itself is malformed (empty, duplicated role, bad digest).
    InvalidManifest {
        /// Human-readable reason.
        reason: String,
    },
    /// A font file parsed but exposes no usable face for the requested index.
    FontFaceMissing {
        /// Role name of the entry.
        role: String,
        /// Face index requested inside the file.
        face_index: u32,
    },
    /// No font in the controlled database covers a requested character.
    MissingGlyph {
        /// Character that could not be shaped.
        character: char,
        /// Code point in `U+XXXX` form.
        code_point: String,
    },
    /// The requested physical font size is not finite or not positive.
    InvalidFontSize {
        /// Points per em, as requested.
        font_size_pt: f64,
        /// Dots per inch, as requested.
        dpi: f64,
    },
    /// The requested wrap width is not finite or not positive.
    InvalidWrapWidth {
        /// Width in physical pixels.
        width_px: f64,
    },
    /// The text contains a newline; the label path shapes single lines only.
    MultiLineText {
        /// Number of line breaks found.
        line_breaks: usize,
    },
    /// The service has no room left for another cache entry.
    CacheCapacity {
        /// Capacity that was exceeded.
        capacity: usize,
    },
    /// The requested raster image exceeds the configured pixel budget.
    RasterBudget {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
        /// Configured maximum pixel count per image.
        limit: u64,
    },
    /// The raster request named a glyph index the face does not contain.
    UnknownGlyph {
        /// Face the request named.
        face: String,
        /// Glyph index inside that face.
        glyph_id: u16,
    },
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FontUnreadable { role, path, reason } => {
                write!(f, "font '{role}' at '{path}' is unreadable: {reason}")
            }
            Self::FontHashMismatch {
                role,
                path,
                expected,
                actual,
            } => write!(
                f,
                "font '{role}' at '{path}' failed SHA-256 verification: expected {expected}, got {actual}"
            ),
            Self::InvalidManifest { reason } => write!(f, "invalid font manifest: {reason}"),
            Self::FontFaceMissing { role, face_index } => {
                write!(f, "font '{role}' has no face at index {face_index}")
            }
            Self::MissingGlyph {
                character,
                code_point,
            } => write!(
                f,
                "no font in the controlled database covers '{character}' ({code_point})"
            ),
            Self::InvalidFontSize { font_size_pt, dpi } => write!(
                f,
                "font size must be finite and positive: {font_size_pt} pt at {dpi} dpi"
            ),
            Self::InvalidWrapWidth { width_px } => {
                write!(f, "wrap width must be finite and positive: {width_px} px")
            }
            Self::MultiLineText { line_breaks } => write!(
                f,
                "the label text path accepts a single line, found {line_breaks} line breaks"
            ),
            Self::CacheCapacity { capacity } => {
                write!(f, "text cache capacity {capacity} exceeded")
            }
            Self::RasterBudget {
                width,
                height,
                limit,
            } => write!(
                f,
                "raster image {width}x{height} exceeds the {limit}-pixel budget"
            ),
            Self::UnknownGlyph { face, glyph_id } => {
                write!(f, "font '{face}' has no glyph {glyph_id}")
            }
        }
    }
}

impl std::error::Error for TextError {}
