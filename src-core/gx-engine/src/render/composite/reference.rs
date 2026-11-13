//! CPU reference compositor (test and audit oracle).
//!
//! Two models are implemented side by side:
//!
//! * [`composite_parts_once`] applies the source alpha once to the **union of
//!   the primitives' sample masks**. This is the C04 model.
//! * [`composite_parts_repeated`] blends every primitive separately. This is the
//!   defect the coverage target exists to prevent, kept here so the regression
//!   test can prove a visible difference instead of only asserting a formula.
//!
//! # Why the union is a bitmask
//!
//! Coverage is a per-sample boolean, not a scalar. Two primitives that each
//! rasterize two of four samples can cover complementary samples, so their union
//! covers four of four. A scalar `max` of the two 0.5 values reports 0.5 and is
//! simply the wrong model. [`union_coverage_masks`] ORs the masks and divides by
//! the sample count, which is the operation the GPU performs when every fragment
//! writes `1.0` with `REPLACE`.
//!
//! Sample positions are not modelled. The oracle proves the union algebra, not
//! that a given GPU sample pattern matches Agg's area coverage.
//!
//! # Agg reference
//!
//! [`agg_source_over`] is an integer transcription of the path Matplotlib uses:
//! `fixed_blender_rgba_plain::blend_pix` (`../matplotlib/src/agg_workaround.h:12-44`,
//! selected in `src/_backend_agg.h:112-116`) with the coverage folded in by
//! `color_type::mult_cover` (`extern/agg24-svn/include/agg_color_rgba.h:397`,
//! `:432`, and `base_shift = 8`, `base_mask = 255` at `:238-256`). It works on
//! straight sRGB8 bytes and reproduces the 8.8 fixed-point truncation, so
//! byte-level comparisons are meaningful. The fixed commit is
//! `d3ca9172e392048ec242b90e8423e88d1a3000b2`.
//!
//! `agg_source_over` is only the `blend_pix` half. The pixel format reaches a
//! blender through `pixfmt_alpha_blend_type::copy_or_blend_pix`
//! (`extern/agg24-svn/include/agg_pixfmt_rgba.h:1590-1617`), which copies the
//! source bytes directly when the cover and the source alpha are both full.
//! [`copy_or_blend`] is that dispatch; a full-alpha sample must use it, because
//! `blend_pix` alone loses one byte on an opaque copy.

use super::blend::{BlendSpace, Srgba8, composite_sample};

/// Agg's `multiply(a, b)` for `rgba8`: `t = a*b + 128; ((t >> 8) + t) >> 8`.
pub fn agg_mult_cover(a: u8, cover: u8) -> u8 {
    let t = u32::from(a) * u32::from(cover) + 128;
    (((t >> 8) + t) >> 8) as u8
}

/// Agg's `fixed_blender_rgba_plain::blend_pix` on straight sRGB8 bytes.
///
/// `alpha` is the already coverage-multiplied source alpha. The destination is
/// premultiplied internally, blended, and divided back to straight, exactly like
/// the reference implementation. This is the same operation fixed-function
/// blending performs on an `Rgba8Unorm` target, except that Agg truncates in
/// 8.8 fixed point while the GPU rounds to the nearest unorm8.
pub fn agg_source_over(dst: Srgba8, src: Srgba8, alpha: u8) -> Srgba8 {
    if alpha == 0 {
        return dst;
    }
    let a = u32::from(dst.a);
    let dr = u32::from(dst.r) * a;
    let dg = u32::from(dst.g) * a;
    let db = u32::from(dst.b) * a;
    let alpha32 = u32::from(alpha);
    let out_a = ((alpha32 + a) << 8) - alpha32 * a;
    let channel = |source: u8, destination_scaled: u32| -> u8 {
        let numerator = (i64::from(source) * 256 - i64::from(destination_scaled))
            * i64::from(alpha32)
            + i64::from(destination_scaled) * 256;
        (numerator / i64::from(out_a)).clamp(0, 255) as u8
    };
    Srgba8 {
        r: channel(src.r, dr),
        g: channel(src.g, dg),
        b: channel(src.b, db),
        a: (out_a >> 8) as u8,
    }
}

/// Agg's `copy_or_blend_pix` dispatch for one already-covered sample.
///
/// At full source alpha the pixel format copies the source bytes and never
/// calls the blender; every other value goes to `blend_pix`. A full-alpha
/// source leaves the destination alpha at 255 over any destination, which is
/// what the copy path stores.
#[must_use]
pub fn copy_or_blend(dst: Srgba8, src: Srgba8, alpha: u8) -> Srgba8 {
    if alpha == 255 {
        Srgba8 {
            r: src.r,
            g: src.g,
            b: src.b,
            a: 255,
        }
    } else {
        agg_source_over(dst, src, alpha)
    }
}

/// Boolean union of the per-primitive sample masks.
pub fn union_masks(parts: &[u8]) -> u8 {
    parts.iter().fold(0_u8, |acc, mask| acc | mask)
}

/// Mask restricted to the samples the target actually has.
fn masked(mask: u8, sample_count: u8) -> u8 {
    let bits = match sample_count {
        0 => 0,
        n if n >= 8 => 0xff,
        n => (1_u8 << n) - 1,
    };
    mask & bits
}

/// Coverage of one sample mask in `0..=1`.
///
/// `sample_count` must be the attachment's sample count; masks are clamped to
/// its low bits so a caller cannot claim coverage of samples that do not exist.
pub fn coverage_of(mask: u8, sample_count: u8) -> f32 {
    if sample_count == 0 {
        return 0.0;
    }
    masked(mask, sample_count).count_ones() as f32 / f32::from(sample_count)
}

/// Union coverage of several primitives, as a fraction in `0..=1`.
pub fn union_coverage_masks(parts: &[u8], sample_count: u8) -> f32 {
    coverage_of(union_masks(parts), sample_count)
}

/// Correct model: one blend per artist with the union of the sample masks.
pub fn composite_parts_once(
    space: BlendSpace,
    dst: Srgba8,
    color: Srgba8,
    artist_alpha: f32,
    masks: &[u8],
    sample_count: u8,
) -> Srgba8 {
    composite_sample(
        space,
        dst,
        color,
        artist_alpha,
        union_coverage_masks(masks, sample_count),
    )
}

/// Defect model: one blend per primitive, each with its own coverage.
///
/// With three full-coverage primitives and `artist_alpha = 0.5` this yields
/// `1 - 0.5^3 = 0.875` instead of `0.5`, which is the colour deepening this
/// module is designed to avoid.
pub fn composite_parts_repeated(
    space: BlendSpace,
    dst: Srgba8,
    color: Srgba8,
    artist_alpha: f32,
    masks: &[u8],
    sample_count: u8,
) -> Srgba8 {
    masks.iter().fold(dst, |acc, mask| {
        composite_sample(
            space,
            acc,
            color,
            artist_alpha,
            coverage_of(*mask, sample_count),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::super::blend::{BlendSpace, Srgba8};
    use super::{
        agg_mult_cover, agg_source_over, composite_parts_once, composite_parts_repeated,
        coverage_of, union_coverage_masks, union_masks,
    };

    const RED: Srgba8 = Srgba8 {
        r: 214,
        g: 39,
        b: 40,
        a: 255,
    };

    #[test]
    fn mult_cover_matches_the_agg_fixed_point_rule() {
        assert_eq!(agg_mult_cover(255, 255), 255);
        assert_eq!(agg_mult_cover(128, 128), 64);
        assert_eq!(agg_mult_cover(0, 255), 0);
    }

    #[test]
    fn agg_source_over_half_alpha_uses_eight_eight_fixed_point() {
        let out = agg_source_over(Srgba8::BLACK, Srgba8::WHITE, 128);
        assert_eq!(out.r, 127);
        assert_eq!(out.a, 255);
    }

    #[test]
    fn complementary_masks_union_to_full_coverage() {
        let masks = [0b0011_u8, 0b1100];
        assert_eq!(union_masks(&masks), 0b1111);
        assert_eq!(union_coverage_masks(&masks, 4), 1.0);
        // The scalar oracle the first draft used would report 0.5 here.
        let scalar_max = masks
            .iter()
            .map(|mask| coverage_of(*mask, 4))
            .fold(0.0_f32, f32::max);
        assert_eq!(scalar_max, 0.5);
    }

    #[test]
    fn identical_masks_do_not_double_coverage() {
        let masks = [0b0101_u8, 0b0101];
        assert_eq!(union_coverage_masks(&masks, 4), 0.5);
    }

    #[test]
    fn partially_overlapping_masks_or_to_their_union() {
        let masks = [0b0011_u8, 0b0110];
        assert_eq!(union_masks(&masks), 0b0111);
        assert_eq!(union_coverage_masks(&masks, 4), 0.75);
    }

    #[test]
    fn masks_are_clamped_to_the_attachment_sample_count() {
        assert_eq!(coverage_of(0xff, 4), 1.0);
        assert_eq!(coverage_of(0b1111, 1), 1.0);
        assert_eq!(coverage_of(0b1110, 1), 0.0);
    }

    #[test]
    fn repeated_blending_of_overlapping_parts_is_darker() {
        let masks = [0b1111_u8, 0b1111, 0b1111];
        let once = composite_parts_once(
            BlendSpace::SrgbEncodedByte,
            Srgba8::WHITE,
            RED,
            0.5,
            &masks,
            4,
        );
        let repeated = composite_parts_repeated(
            BlendSpace::SrgbEncodedByte,
            Srgba8::WHITE,
            RED,
            0.5,
            &masks,
            4,
        );
        assert!(
            once.g > repeated.g + 40,
            "once={once:?} repeated={repeated:?}"
        );
        assert!(
            once.r > repeated.r + 10,
            "once={once:?} repeated={repeated:?}"
        );
        assert_eq!(repeated.a, 255);
    }
}
