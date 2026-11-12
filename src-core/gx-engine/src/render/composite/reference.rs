//! CPU reference compositor (test and audit oracle).
//!
//! Two models are implemented side by side:
//!
//! * [`composite_parts_once`] applies the artist alpha once to the union of the
//!   primitive coverages. This is the C04 model.
//! * [`composite_parts_repeated`] blends every primitive separately. This is the
//!   defect the coverage target exists to prevent, kept here so the regression
//!   test can prove a visible difference instead of only asserting a formula.
//!
//! [`agg_source_over`] is an integer transcription of the Agg path Matplotlib
//! uses: `fixed_blender_rgba_plain::blend_pix` (`../matplotlib/src/agg_workaround.h:23`)
//! with the coverage folded in by `color_type::mult_cover`
//! (`agg_color_rgba.h:397`, `:432` and `agg_pixfmt_rgba.h:189`). It works on
//! straight sRGB8 bytes and deliberately reproduces the fixed-point rounding, so
//! byte-level comparisons are meaningful.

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
/// the reference implementation.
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

/// Union coverage of the primitives that touched one pixel.
///
/// The coverage target stores a constant `1.0` per rasterized sample with
/// `REPLACE`, so overlapping primitives cannot exceed one. Saturation rather
/// than addition is the whole point: `union_coverage(&[1.0, 1.0, 1.0]) == 1.0`.
pub fn union_coverage(parts: &[f32]) -> f32 {
    parts
        .iter()
        .fold(0.0_f32, |acc, part| acc.max(part.clamp(0.0, 1.0)))
}

/// Correct model: one blend per artist with the union coverage.
pub fn composite_parts_once(
    space: BlendSpace,
    dst: Srgba8,
    color: Srgba8,
    artist_alpha: f32,
    parts: &[f32],
) -> Srgba8 {
    composite_sample(space, dst, color, artist_alpha, union_coverage(parts))
}

/// Defect model: one blend per primitive, each with its own coverage.
///
/// With `parts = [1.0, 1.0, 1.0]` and `artist_alpha = 0.5` this yields
/// `1 - 0.5^3 = 0.875` instead of `0.5`, which is the colour deepening this
/// module is designed to avoid.
pub fn composite_parts_repeated(
    space: BlendSpace,
    dst: Srgba8,
    color: Srgba8,
    artist_alpha: f32,
    parts: &[f32],
) -> Srgba8 {
    parts.iter().fold(dst, |acc, part| {
        composite_sample(space, acc, color, artist_alpha, *part)
    })
}

#[cfg(test)]
mod tests {
    use super::super::blend::{BlendSpace, Srgba8};
    use super::{
        agg_mult_cover, agg_source_over, composite_parts_once, composite_parts_repeated,
        union_coverage,
    };

    const WHITE: Srgba8 = Srgba8 {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    const BLACK: Srgba8 = Srgba8 {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };

    #[test]
    fn mult_cover_endpoints_are_exact() {
        assert_eq!(agg_mult_cover(0, 0), 0);
        assert_eq!(agg_mult_cover(255, 255), 255);
        assert_eq!(agg_mult_cover(255, 0), 0);
        assert_eq!(agg_mult_cover(0, 255), 0);
    }

    #[test]
    fn agg_source_over_opaque_source_replaces() {
        let out = agg_source_over(BLACK, WHITE, 255);
        assert_eq!(out, WHITE);
    }

    #[test]
    fn agg_source_over_half_alpha_uses_eight_eight_fixed_point() {
        // 128/255 coverage-scaled alpha on black. The 8.8 fixed-point divisor
        // (Da' = 255.5 * 256) truncates to 127, one below the naive round(128.0).
        let out = agg_source_over(BLACK, WHITE, 128);
        assert_eq!(out.r, 127);
        assert_eq!(out.a, 255);
    }

    #[test]
    fn union_is_saturating_not_additive() {
        assert!((union_coverage(&[1.0, 1.0, 1.0]) - 1.0).abs() < 1e-6);
        assert!((union_coverage(&[0.25, 0.5]) - 0.5).abs() < 1e-6);
        assert!((union_coverage(&[]) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn repeated_blending_of_overlapping_parts_is_darker() {
        let parts = [1.0_f32, 1.0, 1.0];
        let color = Srgba8 {
            r: 200,
            g: 60,
            b: 60,
            a: 255,
        };
        for space in [BlendSpace::SrgbEncodedByte, BlendSpace::Linear] {
            let once = composite_parts_once(space, BLACK, color, 0.5, &parts);
            let repeated = composite_parts_repeated(space, BLACK, color, 0.5, &parts);
            assert!(
                repeated.r > once.r + 20,
                "expected visible darkening, once={} repeated={}",
                once.r,
                repeated.r
            );
            let single = composite_parts_once(space, BLACK, color, 0.5, &[1.0]);
            assert_eq!(once, single);
        }
    }

    #[test]
    fn run_count_does_not_change_single_artist_coverage() {
        let color = Srgba8 {
            r: 20,
            g: 120,
            b: 200,
            a: 255,
        };
        let two_runs = [1.0_f32, 1.0];
        let once = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, color, 0.4, &two_runs);
        let single = composite_parts_once(BlendSpace::SrgbEncodedByte, WHITE, color, 0.4, &[1.0]);
        assert_eq!(once, single);
    }
}
