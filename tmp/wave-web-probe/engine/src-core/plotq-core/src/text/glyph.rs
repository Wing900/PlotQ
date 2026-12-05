//! Normalized glyph output shared by every consumer.
//!
//! [`ShapedText`] is the single layout product of the service. The stock
//! glyphon path (T3) and the PlotQ backend (T4) both read the same instance
//! through an `Arc`, so neither path re-shapes text to claim identical layout.
//!
//! # Coordinate convention
//!
//! Cosmic lays out glyphs with a top-left origin and `+Y` down. PlotQ display
//! space is bottom-left origin with `+Y` up. The adapter flips Y exactly once
//! while building [`GlyphPlacement`]:
//!
//! ```text
//! x_gx = x_cosmic
//! y_gx = -(y_cosmic - baseline_cosmic)
//! ```
//!
//! so `y_gx` is measured from the baseline, positive above it. Subpixel
//! buckets are reported in the same orientation as the rasterizer will see
//! them: `x_bucket` from the horizontal pen position and `y_bucket` from the
//! vertical position after the flip.

use super::metrics::TextMetrics;
use super::types::StyleKey;

/// Quarter-pixel bucket of a glyph's subpixel position.
///
/// Rasterizers cache one bitmap per bucket. The bucket is a property of the
/// physical position, so a label that moves by less than a quarter pixel
/// reuses its bitmap while a larger move may need a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubpixelBucket {
    /// Fractional part rounds to 0.0.
    Zero,
    /// Fractional part rounds to 0.25.
    Quarter,
    /// Fractional part rounds to 0.5.
    Half,
    /// Fractional part rounds to 0.75.
    ThreeQuarter,
}

impl SubpixelBucket {
    /// Bucket for a fractional offset in `[0, 1)`.
    ///
    /// Boundaries follow the quarter-pixel rule used by the raster cache:
    /// `[0, 0.125)` is zero, up to `0.375` is a quarter, up to `0.625` is a
    /// half and up to `0.875` is three quarters; beyond that the value rounds
    /// to zero of the next pixel and the caller's integer part already moved.
    pub fn from_fraction(fraction: f64) -> Self {
        let fraction = fraction.rem_euclid(1.0);
        if fraction < 0.125 {
            Self::Zero
        } else if fraction < 0.375 {
            Self::Quarter
        } else if fraction < 0.625 {
            Self::Half
        } else if fraction < 0.875 {
            Self::ThreeQuarter
        } else {
            Self::Zero
        }
    }

    /// Bucket offset in pixels (`0.0`, `0.25`, `0.5` or `0.75`).
    pub fn offset(self) -> f64 {
        match self {
            Self::Zero => 0.0,
            Self::Quarter => 0.25,
            Self::Half => 0.5,
            Self::ThreeQuarter => 0.75,
        }
    }
}

/// One positioned glyph of a shaped label.
///
/// Positions are baseline-relative PlotQ pixels. Ink is reported as a
/// baseline-relative box so callers never need to know the rasterizer's
/// top-left convention.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphPlacement {
    /// Font database id of the face that produced the glyph.
    pub face_index: u8,
    /// Glyph index inside that face.
    pub glyph_id: u16,
    /// Pen origin of the glyph relative to the label origin, `x` in pixels.
    pub x: f64,
    /// Baseline-relative vertical position, positive above the baseline.
    pub y: f64,
    /// Horizontal advance in pixels.
    pub advance_px: f64,
    /// Horizontal subpixel bucket of the pen position.
    pub x_bucket: SubpixelBucket,
    /// Vertical subpixel bucket of the baseline position.
    pub y_bucket: SubpixelBucket,
    /// Ink box relative to the baseline, or `None` for blank glyphs.
    pub ink: Option<GlyphInk>,
}

/// Ink rectangle of one glyph, relative to that glyph's pen origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphInk {
    /// Left edge in pixels.
    pub min_x: f64,
    /// Bottom edge, positive above the baseline.
    pub min_y: f64,
    /// Right edge in pixels.
    pub max_x: f64,
    /// Top edge, positive above the baseline.
    pub max_y: f64,
}

impl GlyphPlacement {
    /// Ink box relative to the label origin, or `None` when the glyph is blank.
    ///
    /// The glyph's own ink is already baseline-relative (the rasterizer
    /// reports it that way), so only the horizontal pen offset is added.
    pub fn ink_bounds(&self) -> Option<super::metrics::InkBounds> {
        self.ink.map(|ink| super::metrics::InkBounds {
            min_x: self.x + ink.min_x,
            min_y: ink.min_y,
            max_x: self.x + ink.max_x,
            max_y: ink.max_y,
        })
    }
}

/// Shaped, measured layout of one label.
///
/// Shared through `Arc`; a cache hit clones the handle and never copies the
/// glyph vector.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedText {
    /// Label text exactly as supplied.
    ///
    /// Kept so a GPU consumer can rebuild the cosmic buffer for its own
    /// `TextArea` without the caller passing the string again.
    pub text: std::sync::Arc<str>,
    /// Identity of the style this layout was shaped with.
    ///
    /// A consumer that caches one GPU buffer per label keys it by this value
    /// plus the text, so a 10 pt tick label and a 14 pt title never share a
    /// buffer even when their strings match.
    pub style: StyleKey,
    /// Normalized glyphs in visual order.
    pub glyphs: Vec<GlyphPlacement>,
    /// Advance, ink, baseline and line-box metrics.
    pub metrics: TextMetrics,
    /// Whether the layout was produced by a fallback face rather than the
    /// primary face. Reported so a missing-glyph regression is visible.
    pub used_fallback: bool,
}

impl ShapedText {
    /// Label text this layout was shaped from.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Style identity this layout was shaped with.
    pub fn style(&self) -> StyleKey {
        self.style
    }

    /// Glyph count of this layout.
    pub fn glyph_count(&self) -> usize {
        self.glyphs.len()
    }

    /// Distinct face indices present in the layout.
    pub fn faces(&self) -> Vec<u8> {
        let mut faces = Vec::new();
        for glyph in &self.glyphs {
            if !faces.contains(&glyph.face_index) {
                faces.push(glyph.face_index);
            }
        }
        faces
    }
}
