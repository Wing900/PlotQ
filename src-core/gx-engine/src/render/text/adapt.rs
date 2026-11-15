//! The single conversion from GX display pixels to glyphon pixels.
//!
//! GX places a label by its baseline in bottom-left, `+Y` up coordinates.
//! glyphon places a `TextArea` by its top-left corner in top-left, `+Y` down
//! coordinates. Both work in physical pixels, so the only arithmetic here is
//! the vertical flip and the ascent offset.

/// One label placed in glyphon's pixel convention.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphonPlacement {
    /// Left edge of the text area in glyphon pixels.
    pub left: f32,
    /// Top edge of the text area in glyphon pixels.
    pub top: f32,
}

impl GlyphonPlacement {
    /// Convert a GX baseline anchor into a glyphon top-left corner.
    ///
    /// `gx_x` is the pen start of the label, `gx_baseline` its baseline height
    /// above the GX origin, and `ascent_px` the distance from the line box top
    /// to the baseline. `target_height_px` is the full target height, which is
    /// what turns a bottom-left height into a top-left depth.
    pub fn from_gx_baseline(
        gx_x: f64,
        gx_baseline: f64,
        ascent_px: f64,
        target_height_px: u32,
    ) -> Self {
        Self {
            left: gx_x as f32,
            top: (f64::from(target_height_px) - gx_baseline - ascent_px) as f32,
        }
    }

    /// Convert a GX top-left corner into a glyphon top-left corner.
    ///
    /// Use this for furniture placed by its box rather than its baseline, such
    /// as a title anchored to the plot rectangle's top edge.
    pub fn from_gx_top_left(gx_x: f64, gx_top: f64, target_height_px: u32) -> Self {
        Self {
            left: gx_x as f32,
            top: (f64::from(target_height_px) - gx_top) as f32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GlyphonPlacement;

    #[test]
    fn baseline_anchor_flips_and_offsets_by_ascent() {
        let placement = GlyphonPlacement::from_gx_baseline(10.0, 100.0, 8.0, 480);
        assert_eq!(placement.left, 10.0);
        assert_eq!(placement.top, 480.0 - 100.0 - 8.0);
    }

    #[test]
    fn top_left_anchor_only_flips() {
        let placement = GlyphonPlacement::from_gx_top_left(0.0, 400.0, 480);
        assert_eq!(placement.top, 80.0);
    }

    #[test]
    fn a_label_on_the_bottom_edge_lands_at_the_target_bottom() {
        let placement = GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, 480);
        assert_eq!(placement.top, 480.0);
    }
}
