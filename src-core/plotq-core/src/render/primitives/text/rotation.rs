//! Quarter-turn rotated labels on the shared glyphon atlas.
//!
//! glyphon 0.12 has no rotation channel: the instance struct
//! (`GlyphToRender`) and its shader carry position, size, UV, colour, metadata
//! and depth only, and a `TextArea` is placed by its top-left corner. A
//! rotated label therefore cannot go through the stock layout-run path.
//!
//! The route here keeps the task's constraints:
//!
//! - The rotated bitmap enters **the same `TextAtlas`** as horizontal text,
//!   through glyphon's public `CustomGlyph` / `prepare_with_custom` API. No
//!   second atlas, no second `FontSystem`, no new WGSL.
//! - Glyph identity is the PlotQ [`RasterKey`] the CPU raster cache already
//!   uses — face, glyph id, font size, weight, subpixel buckets, flags — plus
//!   the quarter turn. Masks come from [`TextService::raster`], so a repeated
//!   rotated label reuses the resident bitmap and pays only quad math.
//! - Rotation is a placement concern: content and style keep their shape
//!   identities, `rotation = 0` labels never enter this module, and a
//!   rotation change re-runs quad math only — never a re-shape.
//!
//! # Geometry
//!
//! Only exact quarter turns are executable; anything else stays rejected by
//! the batch with a typed error instead of being resampled. All turns are
//! counter-clockwise in PlotQ display space (`+Y` up), matching the C05 slot
//! rotation semantics. A glyph-local point `(x, y)` around the pen origin
//! maps to:
//!
//! ```text
//! 90°  CCW: (x, y) -> (-y, x)
//! 180° CCW: (x, y) -> (-x, -y)
//! 270° CCW: (x, y) -> (y, -x)
//! ```
//!
//! The rasterized bitmap is rotated pixel-exactly by [`rotate_mask`] — no
//! resampling, so rotated ink equals horizontal ink rotated. Quads land in
//! glyphon's top-left frame relative to the label area origin; the label
//! area keeps the placement the horizontal path resolved
//! (`GlyphonPlacement::from_gx_baseline`), so the single Y flip is shared
//! and the ascent correction is applied per quad.

use std::collections::HashMap;
use std::sync::Arc;

use glyphon::{ContentType, CustomGlyph, RasterizedCustomGlyph};

use crate::render::primitives::text::error::TextRenderError;
use crate::text::{CacheFlags, GlyphPlacement, RasterImage, RasterKey, StyleKey, TextService};

/// An executable quarter turn, counter-clockwise in PlotQ display space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuarterTurn {
    /// 90° counter-clockwise (the Y axis name).
    One,
    /// 180°.
    Two,
    /// 270° counter-clockwise (90° clockwise).
    Three,
}

/// Classify a rotation request into an executable quarter turn.
///
/// `0°` (and full turns) classify as `None`: they are the horizontal path and
/// never enter this module. Non-quarter angles are `None` too and stay
/// rejected by the batch with [`TextRenderError::UnsupportedRotation`].
pub fn quarter_turn(degrees: f64) -> Option<QuarterTurn> {
    if !degrees.is_finite() {
        return None;
    }
    let normalized = degrees.rem_euclid(360.0);
    if (normalized - 90.0).abs() < f64::EPSILON {
        Some(QuarterTurn::One)
    } else if (normalized - 180.0).abs() < f64::EPSILON {
        Some(QuarterTurn::Two)
    } else if (normalized - 270.0).abs() < f64::EPSILON {
        Some(QuarterTurn::Three)
    } else {
        None
    }
}

/// Placement of one rotated label: the resolved glyphon area origin plus the
/// turn, the single transform a label's glyphs share.
///
/// `left` and `top` are exactly the label's [`TextArea`](glyphon::TextArea)
/// origin — the same values the horizontal path resolved from the C05 anchor
/// through `GlyphonPlacement::from_gx_baseline`. `ascent_px` is the line-box
/// ascent of the shaped handle, the distance between that area origin and the
/// pen baseline the quads are computed against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelTransform {
    /// Glyphon left of the label area, from the resolved placement.
    pub left: f32,
    /// Glyphon top of the label area, from the resolved placement.
    pub top: f32,
    /// Line-box ascent above the baseline, in pixels.
    pub ascent_px: f64,
    /// Counter-clockwise rotation in degrees; quarter turns only.
    pub rotation_degrees: f64,
}

impl LabelTransform {
    /// Build the transform from a resolved placement and its shaped metrics.
    pub fn from_placement(left: f32, top: f32, ascent_px: f64, rotation_degrees: f64) -> Self {
        Self {
            left,
            top,
            ascent_px,
            rotation_degrees,
        }
    }

    fn turn(&self) -> Option<QuarterTurn> {
        quarter_turn(self.rotation_degrees)
    }
}

/// Rotate one bitmap's alpha bytes by a quarter turn.
///
/// Inputs come from [`TextService::raster`]: row-major, row 0 at the top,
/// `width` bytes per row. Byte at `(row, col)` lands at:
///
/// ```text
/// One   (90° CCW): (w - 1 - col, row)   in a (height, width)-sized bitmap
/// Two   (180°):    (h - 1 - row, w - 1 - col)
/// Three (270° CCW): (col, h - 1 - row) in a (height, width)-sized bitmap
/// ```
///
/// where the pair is `(row, col)` of the rotated bitmap. The result length
/// always equals the source length.
pub fn rotate_mask(turn: QuarterTurn, image: &RasterImage) -> Vec<u8> {
    let w = image.width as usize;
    let h = image.height as usize;
    let mut out = vec![0u8; image.data.len()];
    for row in 0..h {
        for col in 0..w {
            let byte = image.data[row * w + col];
            let (new_row, new_col) = match turn {
                QuarterTurn::One => (w - 1 - col, row),
                QuarterTurn::Two => (h - 1 - row, w - 1 - col),
                QuarterTurn::Three => (col, h - 1 - row),
            };
            let new_width = match turn {
                QuarterTurn::Two => w,
                QuarterTurn::One | QuarterTurn::Three => h,
            };
            out[new_row * new_width + new_col] = byte;
        }
    }
    out
}

/// Quad of one rotated glyph relative to the label area origin, in glyphon's
/// top-left, `+Y` down frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RotatedQuad {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// Quad math for one glyph under a quarter turn.
///
/// `glyph` carries the pen offset `x` and the shaped position; `image` is
/// the horizontal bitmap with swash's bearings (`left` horizontal,
/// `top` positive above the baseline). The result is relative to the label
/// area origin, which sits `ascent_px` above the pen baseline in glyphon
/// terms, so the ascent is added to the quad top.
fn rotated_quad(
    turn: QuarterTurn,
    glyph: &GlyphPlacement,
    image: &RasterImage,
    ascent_px: f64,
) -> RotatedQuad {
    // Bitmap box relative to the glyph origin, PlotQ terms: x in
    // [x + left, x + left + width], baseline-relative y in
    // [top - height, top], `top` positive above the baseline.
    let x = glyph.x;
    let left = f64::from(image.left);
    let top = f64::from(image.top) + glyph.y;
    let w = f64::from(image.width);
    let h = f64::from(image.height);

    let quad = match turn {
        // (x, y) -> (-y, x): box x in [-top, height - top],
        // y in [x + left, x + left + width].
        QuarterTurn::One => RotatedQuad {
            left: -top,
            top: -(x + left + w),
            width: h,
            height: w,
        },
        // (x, y) -> (-x, -y): box x in [-(x + left + width), -(x + left)],
        // y in [-(top), height - top].
        QuarterTurn::Two => RotatedQuad {
            left: -(x + left + w),
            top: top - h,
            width: w,
            height: h,
        },
        // (x, y) -> (y, -x): box x in [top - height, top],
        // y in [-(x + left + width), -(x + left)].
        QuarterTurn::Three => RotatedQuad {
            left: top - h,
            top: x + left,
            width: h,
            height: w,
        },
    };
    RotatedQuad {
        left: quad.left,
        top: quad.top + ascent_px,
        width: quad.width,
        height: quad.height,
    }
}

/// Stable proxy ids and prepared masks for rotated glyphs, owned by
/// [`super::resources::TextResources`] so they survive frames like the atlas.
///
/// glyphon's custom-glyph cache key is `(id, width, height, x_bin, y_bin)`;
/// ids must therefore be content-stable across frames. An id is allocated per
/// `(RasterKey, QuarterTurn)` — the exact identity of a rotated
/// rasterization — and the rotated mask is cached beside it, so a repeated
/// rotated label costs one lookup here on top of the CPU raster cache hit.
#[derive(Debug, Default)]
pub struct RotatedGlyphTable {
    next_id: u16,
    by_key: HashMap<(RasterKey, QuarterTurn), u16>,
    masks: HashMap<u16, Arc<RasterizedCustomGlyph>>,
}

impl RotatedGlyphTable {
    /// Prepared mask for a proxy id, for the glyphon rasterize callback.
    pub fn mask(&self, id: u16) -> Option<RasterizedCustomGlyph> {
        self.masks.get(&id).map(|mask| (**mask).clone())
    }

    /// Rasterize, rotate and register every inked glyph of one label.
    ///
    /// Glyphs whose bitmap is empty (blanks) are skipped. The returned
    /// custom glyphs are positioned relative to the label area origin and
    /// ready for the label's `TextArea`.
    ///
    /// # Errors
    ///
    /// - [`TextRenderError::UnsupportedRotation`] when the transform's
    ///   rotation is not an executable quarter turn.
    /// - [`TextRenderError::Prepare`] when a glyph fails to rasterize or the
    ///   proxy id space is exhausted.
    pub fn prepare_label(
        &mut self,
        service: &mut TextService,
        style: StyleKey,
        transform: &LabelTransform,
        glyphs: &[GlyphPlacement],
    ) -> Result<Vec<CustomGlyph>, TextRenderError> {
        let turn = transform
            .turn()
            .ok_or(TextRenderError::UnsupportedRotation {
                degrees: transform.rotation_degrees,
            })?;

        let font_size = style.font_size_px() as f32;
        let weight = style.weight;
        let flags = CacheFlags::empty();
        let ascent_px = transform.ascent_px;

        let mut out = Vec::with_capacity(glyphs.len());
        for glyph in glyphs {
            let face = service.face_id_of_glyph(glyph);
            let key = RasterKey::new(
                face,
                glyph.glyph_id,
                font_size,
                cosmic_text::fontdb::Weight(weight),
                glyph.x_bucket,
                glyph.y_bucket,
                flags,
            );
            let id = match self.by_key.get(&(key, turn)) {
                Some(id) => *id,
                None => {
                    let (image, _) = service
                        .raster(
                            face,
                            glyph.glyph_id,
                            font_size,
                            weight,
                            glyph.x_bucket,
                            glyph.y_bucket,
                            flags,
                        )
                        .map_err(|error| TextRenderError::Prepare(error.to_string()))?;
                    if image.width == 0 || image.height == 0 {
                        continue;
                    }
                    self.insert(turn, key, &image)?
                }
            };
            let (image, _) = service
                .raster(
                    face,
                    glyph.glyph_id,
                    font_size,
                    weight,
                    glyph.x_bucket,
                    glyph.y_bucket,
                    flags,
                )
                .map_err(|error| TextRenderError::Prepare(error.to_string()))?;
            let quad = rotated_quad(turn, glyph, &image, ascent_px);
            out.push(CustomGlyph {
                id,
                left: quad.left as f32,
                top: quad.top as f32,
                width: quad.width as f32,
                height: quad.height as f32,
                color: None,
                snap_to_physical_pixel: true,
                metadata: 0,
            });
        }
        Ok(out)
    }

    fn insert(
        &mut self,
        turn: QuarterTurn,
        key: RasterKey,
        image: &RasterImage,
    ) -> Result<u16, TextRenderError> {
        if self.next_id == u16::MAX {
            return Err(TextRenderError::Prepare(
                "rotated glyph proxy id space is exhausted".to_string(),
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        self.masks.insert(
            id,
            Arc::new(RasterizedCustomGlyph {
                data: rotate_mask(turn, image),
                content_type: ContentType::Mask,
            }),
        );
        self.by_key.insert((key, turn), id);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        quarter_turn, rotate_mask, rotated_quad, LabelTransform, QuarterTurn, RotatedGlyphTable,
        RotatedQuad,
    };
    use crate::text::{GlyphPlacement, RasterImage, SubpixelBucket};

    fn image(width: u32, height: u32, data: Vec<u8>) -> RasterImage {
        RasterImage {
            width,
            height,
            left: 0,
            top: 0,
            data,
        }
    }

    #[test]
    fn only_exact_quarter_turns_classify() {
        assert_eq!(quarter_turn(0.0), None);
        assert_eq!(quarter_turn(360.0), None);
        assert_eq!(quarter_turn(90.0), Some(QuarterTurn::One));
        assert_eq!(quarter_turn(-270.0), Some(QuarterTurn::One));
        assert_eq!(quarter_turn(450.0), Some(QuarterTurn::One));
        assert_eq!(quarter_turn(180.0), Some(QuarterTurn::Two));
        assert_eq!(quarter_turn(-90.0), Some(QuarterTurn::Three));
        assert_eq!(quarter_turn(270.0), Some(QuarterTurn::Three));
        assert_eq!(quarter_turn(45.0), None);
        assert_eq!(quarter_turn(f64::NAN), None);
    }

    #[test]
    fn quarter_turn_ccw_moves_top_pixel_to_the_left_end() {
        // A vertical two-pixel bar; counter-clockwise puts the top pixel at
        // the left end of the horizontal result.
        let bar = image(1, 2, vec![7, 9]);
        assert_eq!(rotate_mask(QuarterTurn::One, &bar), vec![7, 9]);
        // Turn One output is (height, width) = (2, 1): bytes [top, bottom]
        // become [left, right] of a 2-wide bar.
        let wide = image(2, 1, vec![1, 2]);
        assert_eq!(rotate_mask(QuarterTurn::One, &wide), vec![2, 1]);
    }

    #[test]
    fn all_turns_preserve_bytes_and_round_trip() {
        let img = image(2, 3, vec![1, 2, 3, 4, 5, 6]);
        for turn in [QuarterTurn::One, QuarterTurn::Two, QuarterTurn::Three] {
            let once = rotate_mask(turn, &img);
            assert_eq!(once.len(), 6);
            let twice = rotate_mask(
                turn,
                &RasterImage {
                    width: match turn {
                        QuarterTurn::Two => 2,
                        _ => 3,
                    },
                    height: match turn {
                        QuarterTurn::Two => 3,
                        _ => 2,
                    },
                    left: 0,
                    top: 0,
                    data: once,
                },
            );
            let thrice = rotate_mask(
                turn,
                &RasterImage {
                    width: 2,
                    height: 3,
                    left: 0,
                    top: 0,
                    data: twice,
                },
            );
            let fourth = rotate_mask(
                turn,
                &RasterImage {
                    width: match turn {
                        QuarterTurn::Two => 2,
                        _ => 3,
                    },
                    height: match turn {
                        QuarterTurn::Two => 3,
                        _ => 2,
                    },
                    left: 0,
                    top: 0,
                    data: thrice,
                },
            );
            assert_eq!(fourth, vec![1, 2, 3, 4, 5, 6]);
        }
    }

    #[test]
    fn empty_table_reports_and_misses() {
        let table = RotatedGlyphTable::default();
        assert!(table.by_key.is_empty());
        assert_eq!(table.masks.len(), 0);
        assert!(table.mask(0).is_none());
    }

    #[test]
    fn transform_keeps_placement_and_rotation() {
        let transform = LabelTransform::from_placement(10.0, 20.0, 8.0, 90.0);
        assert_eq!(transform.left, 10.0);
        assert_eq!(transform.top, 20.0);
        assert_eq!(transform.ascent_px, 8.0);
        assert_eq!(transform.turn(), Some(QuarterTurn::One));
    }

    fn glyph(x: f64, y: f64) -> GlyphPlacement {
        GlyphPlacement {
            face_index: 0,
            glyph_id: 1,
            x,
            y,
            advance_px: 6.0,
            x_bucket: SubpixelBucket::from_fraction(0.0),
            y_bucket: SubpixelBucket::from_fraction(0.0),
            ink: None,
        }
    }

    /// A bitmap whose bearings are known: 2 px wide, 3 px tall, sitting 1 px
    /// right of the pen origin and 4 px above the baseline.
    fn bitmap() -> RasterImage {
        RasterImage {
            width: 2,
            height: 3,
            left: 1,
            top: 4,
            data: vec![1, 2, 3, 4, 5, 6],
        }
    }

    /// Every quarter turn must place the glyph box where the rotation of the
    /// horizontal box puts it, and must swap the box extents for odd turns.
    #[test]
    fn every_quarter_turn_places_the_glyph_box_by_rotation() {
        let g = glyph(10.0, 0.0);
        let image = bitmap();
        let ascent = 12.0;

        // Horizontal box in PlotQ terms, relative to the pen origin:
        // x in [x + left, x + left + w] = [11, 13]
        // y in [top - h, top] = [1, 4]
        let one = rotated_quad(QuarterTurn::One, &g, &image, ascent);
        // (x, y) -> (-y, x): x in [-4, -1], y in [11, 13]
        assert_eq!((one.left, one.width), (-4.0, 3.0));
        assert_eq!((one.top, one.height), (-13.0 + ascent, 2.0));

        // The quad is relative to the label area origin, which sits `ascent`
        // above the pen baseline, so every `top` carries that offset.
        let two = rotated_quad(QuarterTurn::Two, &g, &image, ascent);
        // (x, y) -> (-x, -y): x in [-13, -11], y in [-4, -1], and `top` is the
        // box's lower edge, so it takes the ascent plus the box height.
        assert_eq!((two.left, two.width), (-13.0, 2.0));
        assert_eq!((two.top, two.height), (1.0 + ascent, 3.0));

        let three = rotated_quad(QuarterTurn::Three, &g, &image, ascent);
        // (x, y) -> (y, -x): x in [1, 4], y in [-13, -11]. `top` is the box's
        // lower edge in the same frame, so it takes the ascent plus the x span.
        assert_eq!((three.left, three.width), (1.0, 3.0));
        assert_eq!((three.top, three.height), (11.0 + ascent, 2.0));
    }

    /// The glyph's own baseline-relative `y` offset must move the box with it.
    #[test]
    fn a_glyph_y_offset_moves_the_rotated_box() {
        let image = bitmap();
        let flat = rotated_quad(QuarterTurn::One, &glyph(10.0, 0.0), &image, 12.0);
        let lifted = rotated_quad(QuarterTurn::One, &glyph(10.0, 2.0), &image, 12.0);
        assert_eq!(lifted.left, flat.left - 2.0, "a +2 y offset moves x by -2");
        assert_eq!(lifted.top, flat.top, "the y extent is unchanged");
        assert_eq!(lifted.width, flat.width);
        assert_eq!(lifted.height, flat.height);
    }

    /// Rotating the same box by 0, 90, 180 and 270 degrees must preserve its
    /// area and swap its extents on odd turns, so no turn loses or invents ink.
    #[test]
    fn every_turn_preserves_the_glyph_box_area() {
        let g = glyph(10.0, 0.0);
        let image = bitmap();
        let area = f64::from(image.width) * f64::from(image.height);
        let flat = RotatedQuad {
            left: g.x + f64::from(image.left),
            top: f64::from(image.top) - f64::from(image.height),
            width: f64::from(image.width),
            height: f64::from(image.height),
        };
        assert_eq!(flat.width * flat.height, area);
        for turn in [QuarterTurn::One, QuarterTurn::Two, QuarterTurn::Three] {
            let rotated = rotated_quad(turn, &g, &image, 12.0);
            assert_eq!(rotated.width * rotated.height, area, "{turn:?} keeps area");
        }
        let one = rotated_quad(QuarterTurn::One, &g, &image, 12.0);
        let three = rotated_quad(QuarterTurn::Three, &g, &image, 12.0);
        assert_eq!((one.width, one.height), (flat.height, flat.width));
        assert_eq!((three.width, three.height), (flat.height, flat.width));
        let two = rotated_quad(QuarterTurn::Two, &g, &image, 12.0);
        assert_eq!((two.width, two.height), (flat.width, flat.height));
    }
}
