//! Identity of one glyph bitmap in the resident atlas.
//!
//! A resident bitmap is identified by everything that can change the mask,
//! plus the quarter-turn used to rotate it. The mask inputs are exactly the
//! ones the CPU [`RasterKey`] already carries, so the two cannot drift: this
//! type wraps that key instead of restating its fields.
//!
//! Position is deliberately absent. Moving a label changes where an instance
//! is drawn, not which bitmap it samples, so an integer move reuses every key
//! it had.

use crate::text::RasterKey;

/// Key of one rasterized glyph bitmap in the resident atlas.
///
/// Two labels that need the same face, glyph, size, weight, subpixel bucket and
/// turn share one atlas slot. `generation` is filled in by the atlas when the
/// slot is bound, so a stale reference to a recycled slot can be rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResidentGlyphKey {
    /// Raster identity: face, glyph, size, weight, buckets, flags.
    pub raster: RasterKey,
    /// Quarter turn: 0, 1, 2 or 3.
    pub turn: u8,
}

impl ResidentGlyphKey {
    /// Build a key from a raster key and a quarter turn.
    ///
    /// # Errors
    ///
    /// Returns `None` when `turn` is not one of 0, 1, 2, 3. A caller that
    /// rotates by an arbitrary angle must not reach the atlas through this
    /// type at all.
    pub fn new(raster: RasterKey, turn: u8) -> Option<Self> {
        (turn < 4).then_some(Self { raster, turn })
    }

    /// Quarter-turn index.
    pub fn turn(self) -> u8 {
        self.turn
    }
}

/// A glyph that is resident in the atlas, with the generation that bound it.
///
/// The generation is the atlas slot's, not the label's. A caller holding a
/// reference across a growth or an eviction compares generations before
/// trusting the UV coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidentGlyphRef {
    /// Bitmap identity.
    pub key: ResidentGlyphKey,
    /// Atlas slot generation at bind time.
    pub slot_generation: u32,
}

/// One glyph of a label: where it is drawn and which bitmap it draws.
///
/// Positions are PlotQ display pixels, baseline-relative, `+Y` up, exactly as
/// [`crate::text::GlyphPlacement`] reports them. The pen offset within the
/// label is `x`; `y` is the vertical offset from the label baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResidentGlyph {
    /// Bitmap this glyph samples.
    pub glyph_ref: ResidentGlyphRef,
    /// Pen offset from the label origin, horizontal.
    pub x: f64,
    /// Vertical offset from the label baseline, positive above it.
    pub y: f64,
    /// Horizontal advance of this glyph in pixels.
    pub advance_px: f64,
}
