//! The single conversion from PlotQ display pixels to glyphon pixels.
//!
//! PlotQ places a label by its baseline in bottom-left, `+Y` up coordinates.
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

/// The device pixel row one PlotQ vertical coordinate lands on.
///
/// Both text routes have to agree on this, or the same glyph drawn at the same
/// baseline picks different rows and the two images differ by a row. T3 reaches
/// it through glyphon, which truncates the text-area top to `i32` and then
/// works in whole pixels; the resident route keeps `f32` all the way to the
/// shader. This function is the single owner of the conversion, so a change to
/// the rounding rule cannot land on one route only.
///
/// Rounding, not truncation, because that is what glyphon actually does.
///
/// glyphon composes the row in two steps: `x.round() as i32` / `y.round() as
/// i32` for the glyph quad, and
/// `(metadata.line_y * scale_factor).round() as i32 + metadata.y - details.top`
/// for the label. With `scale_factor == 1` and `y == 0` the two collapse to
/// `round(height - baseline)`, and `round` here is Rust's half-away-from-zero.
///
/// Truncation was the earlier model and it is measurably wrong for a fractional
/// baseline: at `baseline = 59.5`, `height = 1000` gives `line_y = 940.5`, where
/// `round` is 941 and `trunc` is 940. The resident route landed one row above
/// the reference (ink rows 119..132 against 120..133). An integral baseline
/// agrees either way, which is why the defect only showed up on fractional
/// positions.
pub fn physical_row(gx_top: f64, target_height_px: u32) -> f32 {
    let glyphon_top = f64::from(target_height_px) - gx_top;
    // `f64::round` is half away from zero, the same rule as `f32::round`.
    glyphon_top.round() as f32
}

/// The device pixel row a PlotQ baseline lands on, offset by the line-box ascent.
///
/// T3: `GlyphonPlacement::from_gx_baseline` then glyphon's `i32` truncation.
/// Resident: the label origin the shader adds to every glyph.
pub fn physical_baseline_row(
    gx_baseline: f64,
    ascent_px: f64,
    target_height_px: u32,
) -> f32 {
    physical_row(gx_baseline + ascent_px, target_height_px)
}

/// Snap a PlotQ vertical coordinate to the device row the other route would use.
///
/// [`physical_baseline_row`] says which glyphon row a PlotQ height lands on. A
/// route that keeps PlotQ coordinates (the resident shader normalises `y / height`
/// directly) needs the same number expressed back in PlotQ space. Doing it here
/// means both routes are pixel-identical by construction: there is one rounding
/// rule, not two copies of it.
pub fn snap_gx_row(gx_y: f64, target_height_px: u32) -> f64 {
    let height = f64::from(target_height_px);
    // glyphon truncates `height - y` to a whole row; the same row in PlotQ space
    // is `height - row`.
    height - f64::from(physical_row(gx_y, target_height_px))
}

impl GlyphonPlacement {
    /// Convert a PlotQ baseline anchor into a glyphon top-left corner.
    ///
    /// `gx_x` is the pen start of the label, `gx_baseline` its baseline height
    /// above the PlotQ origin, and `ascent_px` the distance from the line box top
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

    /// Convert a PlotQ top-left corner into a glyphon top-left corner.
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
    fn the_baseline_row_matches_the_glyphon_rounding() {
        // 192 target, baseline 60, ascent 13.1415: the text-area top is
        // 118.8585 and glyphon rounds it to 119.
        let row = super::physical_baseline_row(60.0, 13.1415, 192);
        assert_eq!(row, 119.0);
        // Both routes read the same number, not two rounded copies of it.
        let placement = GlyphonPlacement::from_gx_baseline(0.0, 60.0, 13.1415, 192);
        assert_eq!(placement.top.round() as i32 as f32, row);
    }

    #[test]
    fn a_fractional_baseline_rounds_where_truncation_would_drop() {
        // The case the two rules split on. Height 1000, baseline 59.5, ascent
        // 13.1415 puts the glyphon top at 927.3585, whose fractional part is
        // above a half: rounding gives top row 927, truncation gives 927 too.
        // The row that actually decides the image is glyphon's `line_y`, which
        // adds the line-box ascent back on; that is what `snap_gx_row` mirrors.
        let top_row = super::physical_baseline_row(59.5, 13.1415, 1000);
        assert_eq!(top_row, 927.0);

        // The fractional half is where the rules disagree, and it is reachable:
        // baseline 59.5 with a zero ascent lands exactly on 940.5.
        let half = super::physical_baseline_row(59.5, 0.0, 1000);
        assert_eq!(half, 941.0, "940.5 must round up, not truncate to 940");

        // An integral baseline agrees under either rule, which is why the
        // defect only ever showed up on fractional positions.
        let integral = super::physical_baseline_row(60.0, 0.0, 1000);
        assert_eq!(integral, 940.0);
    }

    #[test]
    fn snapping_a_gx_row_round_trips_through_the_glyphon_rule() {
        // 60 baseline + 13.1415 ascent on a 192 target is row 119, which is
        // PlotQ height 73.
        let gx = super::snap_gx_row(60.0 + 13.1415, 192);
        assert_eq!(gx, 73.0);
        assert_eq!(192.0 - gx, f64::from(super::physical_baseline_row(60.0, 13.1415, 192)));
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
