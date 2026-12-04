//! Quarter-turn mask rotation and placement for the resident atlas.
//!
//! # One rotation mechanism
//!
//! The T3 reference route rotates masks with `rotation::rotate_mask` before
//! handing them to glyphon. This module is the same operation, expressed on the
//! raw `(width, height, bytes)` triple so the resident path can use it without
//! pulling in glyphon. `rotation::rotate_mask` delegates here, so the two routes
//! cannot drift: a rotated resident glyph and a rotated T3 glyph consume
//! byte-identical masks.
//!
//! # Geometry
//!
//! Rotation is a *placement* concern in both routes. The mask is rotated
//! pixel-exactly (no resampling) and the quad's extents swap on odd turns, so
//! rotated ink equals horizontal ink rotated. The pivot is the glyph's own pen
//! origin, exactly as in T3's `rotated_quad`: a glyph-local box
//! `x in [pen + left, pen + left + w]`, `y in [top - h, top]` maps under
//! `(x, y) -> (-y, x)` (90° CCW) and its two siblings.
//!
//! All turns are counter-clockwise in PlotQ display space (`+Y` up), matching the
//! C05 slot-rotation semantics.
//!
//! # Half-pixel convention
//!
//! glyphon rasterises rotated glyphs on whole pixels: `CustomGlyph` carries
//! `snap_to_physical_pixel`, so its quad corner is a rounded integer and the
//! coverage rule then decides which rows and columns the quad owns. The resident
//! shader keeps PlotQ floats, so a rotated corner has to sit on the same pixel
//! half-cell or the two routes disagree by one row and one column — measured as
//! exactly that before this correction.
//!
//! PlotQ display space has `+Y` up while device rows count downwards, so the same
//! half-cell appears as `+` on the horizontal axis and `-` on the vertical one.
//! Both signs come from [`ROTATED_PIXEL_CENTRE`]; a horizontal path (turn 0)
//! needs neither, because glyphon's horizontal glyphs are laid out by cosmic in
//! whole pixels already.

/// Horizontal move that puts a rotated corner on the pixel half-cell glyphon
/// uses.
///
/// Half a device pixel. The vertical axis applies the same move with the
/// opposite sign, because PlotQ `+Y` runs against device rows.
pub const ROTATED_PIXEL_CENTRE: f64 = 0.5;

/// Rotate one coverage bitmap by a quarter turn.
///
/// `turn` is `0..=3`, counter-clockwise. Turn 0 returns the input unchanged
/// (still copied, so callers can always take ownership of the result).
///
/// Input is row-major with row 0 at the top. Output is row-major with row 0 at
/// the top; odd turns swap width and height. Every output byte is a permutation
/// of exactly one input byte, so no ink is invented or lost.
pub fn rotate_mask(turn: u8, width: u32, height: u32, data: &[u8]) -> (u32, u32, Vec<u8>) {
    let w = width as usize;
    let h = height as usize;
    if turn & 3 == 0 {
        return (width, height, data.to_vec());
    }
    let (out_w, out_h) = if turn & 1 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; data.len()];
    for row in 0..h {
        for col in 0..w {
            let byte = data[row * w + col];
            let (new_row, new_col) = match turn & 3 {
                1 => (w - 1 - col, row),
                2 => (h - 1 - row, w - 1 - col),
                _ => (col, h - 1 - row),
            };
            out[new_row * out_w + new_col] = byte;
        }
    }
    (out_w as u32, out_h as u32, out)
}

/// Bitmap top-left and size of one glyph after a quarter turn, relative to the
/// label's baseline origin, in PlotQ pixels with `+Y` up.
///
/// `pen_x` is the glyph's integer pen offset along the label's writing
/// direction, `left`/`top` are the horizontal raster's bearings, and `glyph_y`
/// is the glyph's baseline-relative vertical offset. The box before rotation is
/// `x in [pen_x + left, pen_x + left + w]`, `y in [glyph_y + top - h,
/// glyph_y + top]`; the returned value is the same box rotated by `turn`.
///
/// `ascent` is the label's line-box ascent, the distance between the label
/// origin (line-box top) and the pen baseline. A quarter turn exchanges the two
/// axes, so the rotated box's horizontal extent comes from the *vertical* one,
/// which is measured from the baseline; the ascent therefore has to be added
/// back. T3 does exactly this in `rotated_quad` (`quad.top + ascent_px`).
/// Leaving it out put every rotated glyph one ascent too low: measured 13 rows
/// at 10 pt.
///
/// The result is what the instance carries: a top-left corner plus extents. A
/// renderer that prefers to rotate in the vertex shader instead must keep the
/// unrotated box and apply the same quarter turn to the quad, which is the
/// identical transformation (both are exact permutations for 90° steps).
///
/// A rotated corner is then moved onto the pixel half-cell glyphon's integer
/// quad lands on; see the module note on the half-pixel convention.
pub fn place_rotated(
    turn: u8,
    pen_x: f64,
    glyph_y: f64,
    ascent: f64,
    left: i16,
    top: i16,
    width: u32,
    height: u32,
) -> (f64, f64, u32, u32) {
    let left = f64::from(left);
    let top = glyph_y + f64::from(top);
    let w = f64::from(width);
    let h = f64::from(height);
    let cx = ROTATED_PIXEL_CENTRE;
    let cy = -ROTATED_PIXEL_CENTRE;
    match turn & 3 {
        // x in [pen + left, pen + left + w], y in [top - h, top]
        0 => (pen_x + left, top, width, height),
        // (x, y) -> (-y, x): x in [-top, h - top], y in [pen + left, pen + left + w]
        1 => (-top + cx, pen_x + left + w + ascent + cy, height, width),
        // (x, y) -> (-x, -y): x in [-(pen + left + w), -(pen + left)],
        // y in [-(top), h - top]
        2 => (
            -(pen_x + left + w) + cx,
            h - top + ascent + cy,
            width,
            height,
        ),
        // (x, y) -> (y, -x): x in [top - h, top], y in [-(pen + left + w), -(pen + left)]
        _ => (top - h + cx, -(pen_x + left) + ascent + cy, height, width),
    }
}

#[cfg(test)]
mod tests {
    use super::{place_rotated, rotate_mask};

    #[test]
    fn turn_zero_is_the_identity() {
        let (w, h, bytes) = rotate_mask(0, 2, 3, &[1, 2, 3, 4, 5, 6]);
        assert_eq!((w, h), (2, 3));
        assert_eq!(bytes, vec![1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn odd_turns_swap_the_extents_and_even_turns_keep_them() {
        let data: Vec<u8> = (0..12).collect();
        let extents = |turn: u8| {
            let (w, h, _) = rotate_mask(turn, 3, 4, &data);
            (w, h)
        };
        assert_eq!(extents(1), (4, 3));
        assert_eq!(extents(2), (3, 4));
        assert_eq!(extents(3), (4, 3));
    }

    #[test]
    fn four_turns_return_the_original_bitmap() {
        let original = vec![1u8, 2, 3, 4, 5, 6];
        let mut width = 2u32;
        let mut height = 3u32;
        let mut data = original.clone();
        for _ in 0..4 {
            let (w, h, rotated) = rotate_mask(1, width, height, &data);
            width = w;
            height = h;
            data = rotated;
        }
        assert_eq!((width, height), (2, 3));
        assert_eq!(data, original);
    }

    #[test]
    fn a_vertical_bar_becomes_horizontal_left_to_right() {
        // One column, two rows: [top, bottom]. A 90° CCW turn puts the top
        // pixel at the left end.
        let (w, h, bytes) = rotate_mask(1, 1, 2, &[7, 9]);
        assert_eq!((w, h), (2, 1));
        assert_eq!(bytes, vec![7, 9]);
        let (w, h, bytes) = rotate_mask(1, 2, 1, &[1, 2]);
        assert_eq!((w, h), (1, 2));
        assert_eq!(bytes, vec![2, 1]);
    }

    /// The placed box must be the rotated version of the unrotated box, and the
    /// extent swap must follow the turn.
    ///
    /// A turned arm carries the half-pixel move onto glyphon's integer quad
    /// corner; the horizontal arm does not, because cosmic already lays it out in
    /// whole pixels. The ascent is zero here so the rotation alone is under test.
    #[test]
    fn placement_matches_the_rotated_box() {
        const A: f64 = 0.0;
        let cx = super::ROTATED_PIXEL_CENTRE;

        // Unrotated box: x in [11, 13], y in [1, 4] (pen 10, left 1, top 4, 2x3).
        let (x, y, w, h) = place_rotated(0, 10.0, 0.0, A, 1, 4, 2, 3);
        assert_eq!((x, y, w, h), (11.0, 4.0, 2, 3));

        // 90° CCW: x in [-4, -1], y in [11, 13].
        let (x, y, w, h) = place_rotated(1, 10.0, 0.0, A, 1, 4, 2, 3);
        assert_eq!((x, y, w, h), (-4.0 + cx, 13.0 - cx, 3, 2));

        // 180°: x in [-13, -11], y in [-4, -1].
        let (x, y, w, h) = place_rotated(2, 10.0, 0.0, A, 1, 4, 2, 3);
        assert_eq!((x, y, w, h), (-13.0 + cx, -1.0 - cx, 2, 3));

        // 270° CCW: x in [1, 4], y in [-13, -11].
        let (x, y, w, h) = place_rotated(3, 10.0, 0.0, A, 1, 4, 2, 3);
        assert_eq!((x, y, w, h), (1.0 + cx, -11.0 - cx, 3, 2));
    }

    /// A quarter turn takes the horizontal extent from the baseline-relative
    /// vertical one, so the ascent has to come back or every rotated glyph sits
    /// one ascent low: measured 13 rows at 10 pt.
    #[test]
    fn a_quarter_turn_adds_the_ascent_to_the_rotated_axis() {
        let without = place_rotated(1, 10.0, 0.0, 0.0, 1, 4, 2, 3);
        let with = place_rotated(1, 10.0, 0.0, 13.5, 1, 4, 2, 3);
        assert_eq!(with.1, without.1 + 13.5, "the ascent lifts the rotated box");
        assert_eq!(with.0, without.0, "the horizontal corner is unaffected");
    }

    #[test]
    fn a_glyph_y_offset_moves_the_placed_box() {
        let flat = place_rotated(1, 10.0, 0.0, 0.0, 1, 4, 2, 3);
        let lifted = place_rotated(1, 10.0, 2.0, 0.0, 1, 4, 2, 3);
        assert_eq!(lifted.0, flat.0 - 2.0, "a +2 y offset moves x by -2");
        assert_eq!(lifted.1, flat.1);
        assert_eq!((lifted.2, lifted.3), (flat.2, flat.3));
    }
}
