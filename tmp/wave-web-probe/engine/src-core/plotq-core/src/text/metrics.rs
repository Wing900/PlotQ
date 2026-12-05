//! Advance, ink and baseline metrics of one shaped label.
//!
//! Three heights are kept apart on purpose:
//!
//! - **advance** decides pen movement and alignment; it exists for every
//!   string, including the empty string and pure whitespace.
//! - **ink** decides clipping; an empty string or a run of spaces has no ink.
//! - **ascent/descent** describe the font's line box and are independent of
//!   both. A label whose glyphs are all lowercase has ink above the baseline
//!   smaller than the font ascent.
//!
//! All values are physical pixels in PlotQ display space (bottom-left origin,
//! `+Y` up). Ascent is positive above the baseline, descent is positive below
//! it, and `baseline` is the baseline's offset from the top of the line box,
//! measured downward in pixels so it can be fed to a top-down rasterizer.

use super::glyph::GlyphPlacement;

/// Axis-aligned ink box in baseline-relative PlotQ pixels.
///
/// `min_y` is positive above the baseline. The box is the union of every
/// glyph's ink rectangle; it is `None` when no glyph has ink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InkBounds {
    /// Left edge relative to the pen origin.
    pub min_x: f64,
    /// Bottom edge relative to the baseline, positive above it.
    pub min_y: f64,
    /// Right edge relative to the pen origin.
    pub max_x: f64,
    /// Top edge relative to the baseline, positive above it.
    pub max_y: f64,
}

impl InkBounds {
    /// Width of the ink box in pixels.
    pub fn width(self) -> f64 {
        self.max_x - self.min_x
    }

    /// Height of the ink box in pixels.
    pub fn height(self) -> f64 {
        self.max_y - self.min_y
    }
}

/// Metrics of one shaped label.
#[derive(Debug, Clone, PartialEq)]
pub struct TextMetrics {
    /// Total pen advance in physical pixels. Defined for every input.
    pub advance_px: f64,
    /// Ink box, or `None` when the label has no visible ink.
    pub ink: Option<InkBounds>,
    /// Font ascent above the baseline, positive, in pixels.
    pub ascent_px: f64,
    /// Font descent below the baseline, positive, in pixels.
    pub descent_px: f64,
    /// Line box height in pixels (`ascent + descent` unless the font
    /// overrides it).
    pub line_height_px: f64,
    /// Baseline offset from the top of the line box, downward, in pixels.
    ///
    /// This is the value a top-left-origin rasterizer needs; PlotQ display space
    /// uses `-baseline` from the line-box top because `+Y` points up.
    pub baseline_px: f64,
    /// Number of glyphs in the shaped layout, including zero-width ones.
    pub glyph_count: usize,
}

impl TextMetrics {
    /// Ink box or a zero-size box at the pen origin.
    ///
    /// Layout code that needs a rectangle for every label uses this; the
    /// distinction between "no ink" and "zero-size ink" stays visible through
    /// [`Self::ink`].
    pub fn ink_or_empty(&self) -> InkBounds {
        self.ink.unwrap_or(InkBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        })
    }
}

/// Metrics computed from a glyph list.
///
/// `glyphs` must already be in PlotQ orientation (baseline-relative, `+Y` up).
/// `baseline_px` is the baseline's distance from the top of the line box,
/// measured downward.
pub(crate) fn metrics_from_glyphs(
    glyphs: &[GlyphPlacement],
    advance_px: f64,
    ascent_px: f64,
    descent_px: f64,
    line_height_px: f64,
    baseline_px: f64,
) -> TextMetrics {
    let mut ink: Option<InkBounds> = None;
    for glyph in glyphs {
        let Some(bounds) = glyph.ink_bounds() else {
            continue;
        };
        ink = Some(match ink {
            None => bounds,
            Some(current) => InkBounds {
                min_x: current.min_x.min(bounds.min_x),
                min_y: current.min_y.min(bounds.min_y),
                max_x: current.max_x.max(bounds.max_x),
                max_y: current.max_y.max(bounds.max_y),
            },
        });
    }

    TextMetrics {
        advance_px,
        ink,
        ascent_px,
        descent_px,
        line_height_px,
        baseline_px,
        glyph_count: glyphs.len(),
    }
}
