//! Adapts already-shaped PlotQ layouts into glyphon text areas.
//!
//! This module reads the shared `Arc<ShapedText>` handles the axis layout
//! produced. It never shapes: a label that is already resident costs one
//! pointer clone here.
//!
//! # Style identity
//!
//! Every spec carries the [`StyleKey`] of the layout it was built from. The
//! key is what makes a 10 pt tick label and a 14 pt title distinct even when
//! their strings match: the GPU buffer cache is keyed by text plus style key,
//! never by text alone.

use crate::text::{ShapedText, StyleKey};

use std::collections::HashSet;

use super::adapt::GlyphonPlacement;
use super::error::TextRenderError;

/// One label ready to be handed to glyphon.
#[derive(Debug, Clone)]
pub struct TextAreaSpec {
    /// Shaped layout shared with the CPU path.
    pub shaped: std::sync::Arc<ShapedText>,
    /// glyphon top-left corner in physical pixels.
    pub placement: GlyphonPlacement,
    /// Per-label clip bounds in glyphon top-left pixels.
    ///
    /// Defaults to glyphon's all-visible bounds; the batch fills the real
    /// value — full target or the clip converted through [`super::clip`] —
    /// when it builds the spec from an identified label.
    pub bounds: super::clip::TextBounds,
    /// Optional quarter-turn glyphs sharing the normal atlas.
    #[cfg(feature = "gpu-text")]
    pub custom_glyphs: Vec<glyphon::CustomGlyph>,
    /// Text color as sRGB8.
    pub color: [u8; 4],
    /// Style the layout was shaped with.
    ///
    /// Taken from the shaped handle, so a caller cannot hand glyphon a buffer
    /// built at one size while claiming another.
    pub style: StyleKey,
}

impl TextAreaSpec {
    /// Build a spec from a shaped handle and a PlotQ baseline anchor.
    ///
    /// `gx_x` is the pen start, `gx_baseline` the baseline height above the PlotQ
    /// origin. The ascent comes from the layout itself, so the caller never
    /// supplies a line box. The clip is the full target.
    pub fn from_baseline(
        shaped: std::sync::Arc<ShapedText>,
        gx_x: f64,
        gx_baseline: f64,
        target_height_px: u32,
        color: [u8; 4],
    ) -> Self {
        let placement = GlyphonPlacement::from_gx_baseline(
            gx_x,
            gx_baseline,
            shaped.metrics.ascent_px,
            target_height_px,
        );
        Self::with_placement(shaped, placement, color)
    }

    /// Build a spec from a shaped handle and a PlotQ top-left corner.
    pub fn from_top_left(
        shaped: std::sync::Arc<ShapedText>,
        gx_x: f64,
        gx_top: f64,
        target_height_px: u32,
        color: [u8; 4],
    ) -> Self {
        let placement = GlyphonPlacement::from_gx_top_left(gx_x, gx_top, target_height_px);
        Self::with_placement(shaped, placement, color)
    }

    fn with_placement(
        shaped: std::sync::Arc<ShapedText>,
        placement: GlyphonPlacement,
        color: [u8; 4],
    ) -> Self {
        Self {
            style: shaped.style(),
            shaped,
            placement,
            bounds: super::clip::TextBounds::default(),
            #[cfg(feature = "gpu-text")]
            custom_glyphs: Vec::new(),
            color,
        }
    }

    /// Glyph count of this label.
    pub fn glyph_count(&self) -> usize {
        self.shaped.glyph_count()
    }

    /// Label text this spec draws.
    pub fn text(&self) -> &str {
        self.shaped.text()
    }

    /// Cache identity of this label: its text plus its style key.
    ///
    /// Two specs with the same identity draw the same glyphs, so one glyphon
    /// buffer serves both. Two specs with the same text and different sizes
    /// have different identities and therefore different buffers.
    pub fn cache_identity(&self) -> (String, StyleKey) {
        (self.text().to_string(), self.style)
    }
}

/// Validate that every spec lies inside the target horizontally.
///
/// glyphon clips vertically through `TextBounds`; a label whose pen starts
/// left of the target or beyond its right edge would silently vanish, so it is
/// rejected here instead.
pub fn validate_specs(specs: &[TextAreaSpec], target_width: u32) -> Result<(), TextRenderError> {
    if specs.is_empty() {
        return Err(TextRenderError::EmptyOverlay);
    }
    for spec in specs {
        let left = spec.placement.left;
        if left < 0.0 || left > target_width as f32 {
            return Err(TextRenderError::OutsideTarget {
                left: left as i32,
                top: spec.placement.top as i32,
            });
        }
    }
    Ok(())
}

/// Total glyph count across every spec.
pub fn total_glyphs(specs: &[TextAreaSpec]) -> usize {
    specs.iter().map(TextAreaSpec::glyph_count).sum()
}

/// Distinct cache identities across `specs`, in first-seen order.
///
/// A chart that draws the same string at two sizes yields two identities, so
/// this is the exact number of glyphon buffers the overlay needs.
pub fn distinct_buffers(specs: &[TextAreaSpec]) -> usize {
    let mut seen: HashSet<(String, StyleKey)> = HashSet::new();
    for spec in specs {
        seen.insert(spec.cache_identity());
    }
    seen.len()
}
