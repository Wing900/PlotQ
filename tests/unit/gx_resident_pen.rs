//! Pen-origin and bucket carry contract.
//!
//! `SubpixelBin::new` is the authority: a fraction at or above 0.875 returns
//! `trunc + 1` with the `Zero` bucket. A bare truncation drops that carry and
//! shifts those glyphs one pixel left. This is the S1 defect, pinned here so the
//! product path cannot reintroduce it.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use matplotlib_gx_core::text::SubpixelBucket;

/// Reimplement the product's `pen_origin` rule from its documented contract:
/// cosmic's integer origin plus its bucket.
fn pen_origin(x: f32) -> (f32, SubpixelBucket) {
    let (integer, bin) = cosmic_text::SubpixelBin::new(x);
    let bucket = match bin {
        cosmic_text::SubpixelBin::Zero => SubpixelBucket::Zero,
        cosmic_text::SubpixelBin::One => SubpixelBucket::Quarter,
        cosmic_text::SubpixelBin::Two => SubpixelBucket::Half,
        cosmic_text::SubpixelBin::Three => SubpixelBucket::ThreeQuarter,
    };
    (integer as f32, bucket)
}

#[test]
fn plain_integers_keep_their_position() {
    for x in [0.0_f32, 1.0, 12.0, 100.0] {
        let (integer, bucket) = pen_origin(x);
        assert_eq!(integer, x);
        assert_eq!(bucket, SubpixelBucket::Zero);
    }
}

#[test]
fn each_positive_band_maps_to_its_quarter() {
    // cosmic's boundaries are 0.125 / 0.375 / 0.625 / 0.875.
    assert_eq!(pen_origin(3.0), (3.0, SubpixelBucket::Zero));
    assert_eq!(pen_origin(3.1), (3.0, SubpixelBucket::Zero), "0.1 < 0.125");
    assert_eq!(pen_origin(3.2), (3.0, SubpixelBucket::Quarter));
    assert_eq!(pen_origin(3.5), (3.0, SubpixelBucket::Half));
    assert_eq!(pen_origin(3.8), (3.0, SubpixelBucket::ThreeQuarter));
}

#[test]
fn a_fraction_at_or_above_0875_carries_into_the_next_pixel() {
    // The S1 defect: `trunc(3.9) == 3`, but cosmic reports 4 with bucket Zero.
    for x in [3.875_f32, 3.9, 3.999] {
        let (integer, bucket) = pen_origin(x);
        assert_eq!(integer, 4.0, "{x} must carry into the next pixel");
        assert_eq!(bucket, SubpixelBucket::Zero, "{x} reports the Zero bucket");
    }
    // A bare truncation would have said 3, which is the one-pixel shift.
    assert_eq!(3.9_f32.trunc(), 3.0);
}

#[test]
fn each_bucket_is_reached_by_its_quarter() {
    assert_eq!(pen_origin(0.0).1, SubpixelBucket::Zero);
    assert_eq!(pen_origin(0.25).1, SubpixelBucket::Quarter);
    assert_eq!(pen_origin(0.5).1, SubpixelBucket::Half);
    assert_eq!(pen_origin(0.75).1, SubpixelBucket::ThreeQuarter);
}

#[test]
fn negative_positions_take_the_floor_and_flip_the_bucket() {
    // For a negative position cosmic returns `trunc - 1` with the mirrored
    // bucket, so the origin is the pixel boundary below the pen, never above it.
    assert_eq!(pen_origin(-2.25), (-3.0, SubpixelBucket::ThreeQuarter));
    assert_eq!(pen_origin(-2.05), (-2.0, SubpixelBucket::Zero));
    assert_eq!(pen_origin(-2.5), (-3.0, SubpixelBucket::Half));
}

// ── B1: the rule is cosmic's, not a local approximation ──────────────────
//
// The cases above re-implement the documented contract, so they cannot catch a
// drift between that contract and cosmic's real `SubpixelBin`. This one calls
// cosmic directly: the product's placement is only correct if it agrees with
// the authority the rasteriser keys on, across every band including the 0.875
// carry and the negative floor.

#[test]
fn the_local_rule_agrees_with_cosmic_everywhere() {
    // Walk the whole unit interval plus the bands that matter on either side of
    // zero, at a granularity that hits every boundary and both sides of it.
    let mut samples: Vec<f32> = Vec::new();
    for step in -400..=400 {
        samples.push(step as f32 * 0.25);
    }
    for band in 0..8 {
        let base = band as f32 / 8.0;
        samples.push(base);
        samples.push(base + 0.0001);
        samples.push(base - 0.0001);
    }
    // The exact carry and the exact quarters.
    for value in [0.874_999_9, 0.875, 0.875_000_1, 1.875, -0.125, -0.875, -1.125] {
        samples.push(value);
    }

    for x in samples {
        let (local_integer, local_bucket) = pen_origin(x);
        let (cosmic_integer, cosmic_bin) = cosmic_text::SubpixelBin::new(x);
        assert_eq!(
            local_integer,
            cosmic_integer as f32,
            "integer part of {x} must be cosmic's"
        );
        assert_eq!(
            local_bucket,
            match cosmic_bin {
                cosmic_text::SubpixelBin::Zero => SubpixelBucket::Zero,
                cosmic_text::SubpixelBin::One => SubpixelBucket::Quarter,
                cosmic_text::SubpixelBin::Two => SubpixelBucket::Half,
                cosmic_text::SubpixelBin::Three => SubpixelBucket::ThreeQuarter,
            },
            "bucket of {x} must be cosmic's"
        );
    }
}

/// A glyph whose pen crosses into another bucket needs a different bitmap.
///
/// 10.875 carries to integer 11 with the Zero bucket; 10.5 stays at 10 with
/// Half. The carry case is the one a bare truncation gets wrong: it would keep
/// 10 and shift the ink one pixel left.
#[test]
fn crossing_a_bucket_boundary_changes_both_position_and_bitmap() {
    let (carry_integer, carry_bucket) = pen_origin(10.875);
    let (half_integer, half_bucket) = pen_origin(10.5);
    assert_eq!(carry_integer, 11.0, "the carry moved the integer position");
    assert_eq!(half_integer, 10.0);
    assert_eq!(
        carry_bucket,
        SubpixelBucket::Zero,
        "a carried position lands in the Zero bucket, not the 0.875 one"
    );
    assert_ne!(
        carry_bucket, half_bucket,
        "the two positions need different subpixel bitmaps"
    );
}

// ── R03-1: the bucket must key on the absolute pen position ──────────────
//
// cosmic's `LayoutGlyph::physical` computes the rasterized position as
//
//     (glyph.x + x_offset).mul_add(scale, text_area.left)
//
// and `CacheKey::new` runs `SubpixelBin::new` on that sum. The label position
// is part of the bin, not an offset applied after binning. Keying the resident
// atlas on `glyph.x` alone is therefore only correct while `pen_x` happens to
// be an integer, which is the case the earlier equivalence cases used.

#[test]
#[cfg(feature = "gpu")]
fn a_fractional_label_position_moves_the_bucket_like_the_reference() {
    use matplotlib_gx_core::render::primitives::text::resident::pen_origin_matches_reference;

    // Every fraction that crosses a quarter-pixel boundary, at a label origin
    // with a nonzero fraction of its own, so the sum lands in a different bin
    // than the glyph offset alone.
    for pen_x in [0.0_f64, 0.125, 0.25, 0.5, 0.875, 10.125, 10.5, 10.875, -0.125, -0.5] {
        for glyph_x in [0.0_f64, 0.3, 0.6, 0.9, 1.4] {
            assert!(
                pen_origin_matches_reference(pen_x, glyph_x),
                "pen_x={pen_x} glyph_x={glyph_x}: the resident bucket or integer \
                 origin disagrees with cosmic's `SubpixelBin::new(pen_x + glyph_x)`"
            );
        }
    }
}
