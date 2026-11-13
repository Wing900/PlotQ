//! Color protocol and blending math for C04 (experimental).
//!
//! # The default is encoded-byte Source-over
//!
//! Matplotlib's Agg backend stores straight RGBA8 and blends the **sRGB-encoded
//! bytes**: `_backend_agg.h:112-116` selects `fixed_blender_rgba_plain`, and
//! `src/agg_workaround.h:12-44` is that blender. Its arithmetic runs on the
//! stored bytes, not on decoded light. This module therefore takes the encoded
//! representation as the contract and keeps a separate, clearly labelled linear
//! model for experiments.
//!
//! | type | encoding | alpha | used by |
//! |---|---|---|---|
//! | [`Srgba8`] | sRGB bytes | straight | model input, composite uniform, PNG output |
//! | [`PremultipliedSrgb8`] | sRGB bytes | premultiplied | transparent-background scene storage |
//! | [`LinearRgba`] | linear light `f32` | straight | the experimental linear model only |
//! | [`PremultipliedLinear`] | linear light `f32` | premultiplied | the experimental linear model only |
//!
//! # Storage contracts
//!
//! - **Opaque background**: the scene target is `Rgba8Unorm` and holds straight
//!   encoded bytes. With an opaque destination, premultiplied source over
//!   straight destination and straight source over straight destination are the
//!   same arithmetic, so one blend state serves both and the readback needs no
//!   transform.
//! - **Transparent background**: the same target is cleared to a premultiplied
//!   value and accumulates premultiplied encoded bytes. Readback divides by
//!   alpha **in the encoded domain**, which is the exact inverse of what was
//!   stored. This division is only valid because the stored value is encoded
//!   premultiplied; it is not valid for linear premultiplied values that were
//!   encoded afterwards. [`linear_premultiplied_trap`] pins that difference.
//!
//! # What the GPU does that Agg does not
//!
//! Fixed-function blending rounds each channel to the nearest unorm8; Agg's
//! `mult_cover`/`blend_pix` use 8.8 fixed-point truncation
//! (`agg_color_rgba.h:432`, `:397`). On an opaque destination the two agree in
//! formula and can differ by one count per channel per step, accumulating over
//! artists. That is a documented rounding difference, not a claim of identity,
//! and it is why `composite/reference.rs` keeps the integer oracle.

/// sRGB-encoded straight RGBA8 color, matching the model and PNG storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Srgba8 {
    /// Red, sRGB encoded.
    pub r: u8,
    /// Green, sRGB encoded.
    pub g: u8,
    /// Blue, sRGB encoded.
    pub b: u8,
    /// Straight (non-premultiplied) alpha.
    pub a: u8,
}

/// sRGB-encoded premultiplied RGBA8.
///
/// Produced by the transparent-background path: the shader writes
/// `rgb * alpha` as an encoded value and the target accumulates it. Alpha is
/// the coverage-scaled source alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PremultipliedSrgb8 {
    /// Red multiplied by alpha, sRGB encoded.
    pub r: u8,
    /// Green multiplied by alpha, sRGB encoded.
    pub g: u8,
    /// Blue multiplied by alpha, sRGB encoded.
    pub b: u8,
    /// Alpha.
    pub a: u8,
}

/// Linear-light straight RGBA in `0..=1`. Experimental model only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearRgba {
    /// Red, linear light.
    pub r: f32,
    /// Green, linear light.
    pub g: f32,
    /// Blue, linear light.
    pub b: f32,
    /// Straight alpha.
    pub a: f32,
}

/// Linear-light premultiplied RGBA. Experimental model only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PremultipliedLinear {
    /// Red multiplied by alpha.
    pub r: f32,
    /// Green multiplied by alpha.
    pub g: f32,
    /// Blue multiplied by alpha.
    pub b: f32,
    /// Alpha.
    pub a: f32,
}

/// Which space a blend happens in.
///
/// [`BlendSpace::SrgbEncodedByte`] is the compatible default and the only space
/// the production route may use. [`BlendSpace::Linear`] exists so the difference
/// can be measured; selecting it changes the storage contract and must not be
/// mixed with encoded storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendSpace {
    /// Blend sRGB-encoded bytes, matching Agg's stored-byte arithmetic.
    SrgbEncodedByte,
    /// Blend decoded linear-light values. Experimental.
    Linear,
}

impl BlendSpace {
    /// The compatible default.
    pub const DEFAULT: Self = Self::SrgbEncodedByte;
}

/// sRGB electro-optical transfer function for one byte.
pub fn srgb_to_linear_byte(byte: u8) -> f32 {
    srgb_to_linear_f32(f32::from(byte) / 255.0)
}

/// sRGB electro-optical transfer function for a normalized value.
pub fn srgb_to_linear_f32(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// Inverse sRGB transfer function for a linear value.
pub fn linear_to_srgb_f32(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

/// Quantize a linear value to an sRGB byte with round-half-up.
pub fn linear_to_srgb_byte(value: f32) -> u8 {
    let encoded = linear_to_srgb_f32(value) as f64;
    (encoded * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

impl Srgba8 {
    /// Opaque black.
    pub const BLACK: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };

    /// Opaque white.
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };

    /// Fully transparent black.
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    /// Straight alpha in `0..=1`.
    pub fn alpha(self) -> f32 {
        f32::from(self.a) / 255.0
    }

    /// Encoded channels as `0..=1` floats, alpha last, for the composite
    /// uniform.
    pub fn to_encoded_f32(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.a) / 255.0,
        ]
    }

    /// Premultiply the encoded channels by one source alpha.
    ///
    /// This is the transparent-background storage value. `alpha` is the
    /// coverage-scaled source alpha, not the color's own alpha.
    pub fn premultiplied(self, alpha: f32) -> PremultipliedSrgb8 {
        let alpha = alpha.clamp(0.0, 1.0);
        let channel = |value: u8| (f32::from(value) * alpha + 0.5).floor() as u8;
        PremultipliedSrgb8 {
            r: channel(self.r),
            g: channel(self.g),
            b: channel(self.b),
            a: (alpha * 255.0 + 0.5).floor() as u8,
        }
    }

    /// Decode to linear light. Alpha passes through unchanged.
    pub fn to_linear(self) -> LinearRgba {
        LinearRgba {
            r: srgb_to_linear_byte(self.r),
            g: srgb_to_linear_byte(self.g),
            b: srgb_to_linear_byte(self.b),
            a: self.alpha(),
        }
    }
}

impl PremultipliedSrgb8 {
    /// Fully transparent premultiplied color.
    pub const TRANSPARENT: Self = Self {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    /// Divide out alpha in the encoded domain.
    ///
    /// Valid only for values stored premultiplied in this same encoded space.
    /// With zero alpha the result is transparent black, which is the only
    /// straight color that carries no information.
    pub fn demultiply(self) -> Srgba8 {
        if self.a == 0 {
            return Srgba8::TRANSPARENT;
        }
        let a = f32::from(self.a);
        let channel = |value: u8| (f32::from(value) * 255.0 / a + 0.5).floor().min(255.0) as u8;
        Srgba8 {
            r: channel(self.r),
            g: channel(self.g),
            b: channel(self.b),
            a: self.a,
        }
    }
}

impl LinearRgba {
    /// Encode back to straight sRGB bytes.
    pub fn to_srgb8(self) -> Srgba8 {
        Srgba8 {
            r: linear_to_srgb_byte(self.r),
            g: linear_to_srgb_byte(self.g),
            b: linear_to_srgb_byte(self.b),
            a: (self.a.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8,
        }
    }

    /// Premultiply the color channels by alpha, in linear light.
    pub fn premultiplied(self) -> PremultipliedLinear {
        let a = self.a.clamp(0.0, 1.0);
        PremultipliedLinear {
            r: self.r.max(0.0) * a,
            g: self.g.max(0.0) * a,
            b: self.b.max(0.0) * a,
            a,
        }
    }
}

impl PremultipliedLinear {
    /// Recover straight sRGB8 **correctly**: decode is unnecessary because the
    /// value is already linear, so divide in linear light and encode afterwards.
    pub fn to_straight_srgb8(self) -> Srgba8 {
        if self.a <= 0.0 {
            return Srgba8::TRANSPARENT;
        }
        LinearRgba {
            r: self.r / self.a,
            g: self.g / self.a,
            b: self.b / self.a,
            a: self.a,
        }
        .to_srgb8()
    }
}

/// The rejected operation the first draft suggested, kept as a regression
/// fixture.
///
/// A linear premultiplied value 0.5 at alpha 0.5 stores as about 137 when
/// encoded. Dividing that encoded byte by 0.5 gives about 274, which clamps to
/// 255; the correct straight encoded value is about 188. Encoding first and
/// dividing afterwards is not the inverse of premultiplying in linear light.
pub fn linear_premultiplied_trap() -> (u8, u8, u8) {
    let premultiplied_encoded = linear_to_srgb_byte(0.25);
    let naive = (f64::from(premultiplied_encoded) / 0.5 + 0.5)
        .floor()
        .min(255.0) as u8;
    let correct = PremultipliedLinear {
        r: 0.25,
        g: 0.25,
        b: 0.25,
        a: 0.5,
    }
    .to_straight_srgb8()
    .r;
    (premultiplied_encoded, naive, correct)
}

/// Premultiplied Source-over in linear light. Experimental model only.
pub fn source_over(dst: PremultipliedLinear, src: PremultipliedLinear) -> PremultipliedLinear {
    let keep = 1.0 - src.a.clamp(0.0, 1.0);
    PremultipliedLinear {
        r: src.r + dst.r * keep,
        g: src.g + dst.g * keep,
        b: src.b + dst.b * keep,
        a: src.a + dst.a * keep,
    }
}

/// Source alpha for one artist: the resolved artist alpha times coverage.
///
/// The artist alpha is applied here and nowhere else. Calling this once per
/// pixel is what keeps body/join/cap overlap from compounding it.
pub fn effective_alpha(artist_alpha: f32, coverage: f32) -> f32 {
    (artist_alpha.clamp(0.0, 1.0) * coverage.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// Composite one artist sample into an sRGB8 destination.
///
/// `coverage` is the resolved coverage of the artist's geometry in `0..=1`.
/// Default [`BlendSpace::SrgbEncodedByte`] delegates to the Agg integer oracle,
/// so the CPU model and the reference share one implementation. The linear
/// branch exists only to keep the difference measurable.
///
/// A full-alpha, full-coverage sample is an opaque copy. Agg reaches that case
/// through `copy_or_blend_pix`, which copies the source bytes instead of calling
/// the blender, and the GPU's fixed-function blend reproduces it exactly. Both
/// branches take the same shortcut, so a fully opaque layer never depends on a
/// float round-trip.
///
/// The output alpha is the **resolved** source alpha, never the source color's
/// own alpha byte. `artist_alpha` is the already-resolved Artist alpha and the
/// shader overwrites the uniform's alpha with it; a color such as
/// `(200, 40, 90, 128)` under an explicit `alpha=1` therefore composites to
/// `(200, 40, 90, 255)`, which is what `copy_or_blend` stores at full cover.
pub fn composite_sample(
    space: BlendSpace,
    dst: Srgba8,
    color: Srgba8,
    artist_alpha: f32,
    coverage: f32,
) -> Srgba8 {
    let alpha = effective_alpha(artist_alpha, coverage);
    if alpha >= 1.0 {
        return Srgba8 {
            r: color.r,
            g: color.g,
            b: color.b,
            a: 255,
        };
    }
    match space {
        BlendSpace::SrgbEncodedByte => {
            let alpha_byte = (alpha * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
            super::reference::copy_or_blend(dst, color, alpha_byte)
        }
        BlendSpace::Linear => {
            let src = LinearRgba {
                r: color.to_linear().r,
                g: color.to_linear().g,
                b: color.to_linear().b,
                a: alpha,
            }
            .premultiplied();
            let dst_premul = dst.to_linear().premultiplied();
            source_over(dst_premul, src).to_straight_srgb8()
        }
    }
}

/// Demultiply one row of premultiplied encoded RGBA8 in place.
///
/// This is the readback step for a transparent background. It operates on
/// encoded bytes because that is what was stored; do not use it on a linear
/// premultiplied buffer.
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn demultiply_encoded_row(row: &mut [u8]) {
    for pixel in row.chunks_exact_mut(4) {
        let stored = PremultipliedSrgb8 {
            r: pixel[0],
            g: pixel[1],
            b: pixel[2],
            a: pixel[3],
        }
        .demultiply();
        pixel[0] = stored.r;
        pixel[1] = stored.g;
        pixel[2] = stored.b;
        pixel[3] = stored.a;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BlendSpace, LinearRgba, PremultipliedLinear, PremultipliedSrgb8, Srgba8, composite_sample,
        demultiply_encoded_row, effective_alpha, linear_premultiplied_trap, linear_to_srgb_byte,
        srgb_to_linear_byte,
    };

    #[test]
    fn srgb_round_trip_is_stable_for_all_bytes() {
        for byte in 0..=255_u8 {
            let linear = srgb_to_linear_byte(byte);
            assert_eq!(linear_to_srgb_byte(linear), byte, "byte {byte}");
        }
    }

    #[test]
    fn alpha_one_matches_opaque_copy() {
        let dst = Srgba8 {
            r: 10,
            g: 200,
            b: 30,
            a: 255,
        };
        let color = Srgba8 {
            r: 200,
            g: 40,
            b: 90,
            a: 255,
        };
        for space in [BlendSpace::Linear, BlendSpace::SrgbEncodedByte] {
            assert_eq!(composite_sample(space, dst, color, 1.0, 1.0), color);
        }
    }

    #[test]
    fn full_resolved_alpha_overrides_the_color_alpha_byte() {
        let dst = Srgba8 {
            r: 10,
            g: 200,
            b: 30,
            a: 64,
        };
        // The resolved Artist alpha is the only source alpha. `color.a` is not
        // part of the composite uniform: the shader replaces it.
        for color_alpha in [0_u8, 128, 255] {
            let color = Srgba8 {
                r: 200,
                g: 40,
                b: 90,
                a: color_alpha,
            };
            for space in [BlendSpace::Linear, BlendSpace::SrgbEncodedByte] {
                assert_eq!(
                    composite_sample(space, dst, color, 1.0, 1.0),
                    Srgba8 {
                        r: 200,
                        g: 40,
                        b: 90,
                        a: 255,
                    },
                    "space={space:?} color_alpha={color_alpha}"
                );
            }
        }
    }

    #[test]
    fn inherited_translucent_color_alpha_still_runs_the_blender() {
        let dst = Srgba8 {
            r: 10,
            g: 200,
            b: 30,
            a: 255,
        };
        let color = Srgba8 {
            r: 200,
            g: 40,
            b: 90,
            a: 128,
        };
        let inherited = f32::from(128_u8) / 255.0;
        for space in [BlendSpace::Linear, BlendSpace::SrgbEncodedByte] {
            let out = composite_sample(space, dst, color, inherited, 1.0);
            assert_eq!(out.a, 255);
            assert_ne!(out, dst, "space={space:?} blended nothing");
            assert_ne!(out, color, "space={space:?} copied instead of blending");
        }
        // Alpha zero still keeps the destination byte for byte.
        for space in [BlendSpace::Linear, BlendSpace::SrgbEncodedByte] {
            assert_eq!(composite_sample(space, dst, color, 0.0, 1.0), dst);
        }
    }

    #[test]
    fn alpha_zero_keeps_destination() {
        let dst = Srgba8 {
            r: 10,
            g: 200,
            b: 30,
            a: 128,
        };
        let color = Srgba8 {
            r: 200,
            g: 40,
            b: 90,
            a: 255,
        };
        for space in [BlendSpace::Linear, BlendSpace::SrgbEncodedByte] {
            assert_eq!(composite_sample(space, dst, color, 0.0, 1.0), dst);
            assert_eq!(composite_sample(space, dst, color, 1.0, 0.0), dst);
        }
    }

    #[test]
    fn linear_and_encoded_spaces_differ_at_half_alpha() {
        let dst = Srgba8::WHITE;
        let color = Srgba8 {
            r: 128,
            g: 128,
            b: 128,
            a: 255,
        };
        let linear = composite_sample(BlendSpace::Linear, dst, color, 0.5, 1.0);
        let encoded = composite_sample(BlendSpace::SrgbEncodedByte, dst, color, 0.5, 1.0);
        // Encoded-byte blend: 191. Linear-light blend re-encoded: 205.
        assert_eq!(encoded.r, 191);
        assert_eq!(linear.r, 205);
        assert!(linear.r > encoded.r);
    }

    #[test]
    fn default_space_is_the_compatible_one() {
        assert_eq!(BlendSpace::DEFAULT, BlendSpace::SrgbEncodedByte);
    }

    #[test]
    fn coverage_scales_source_alpha_once() {
        assert!((effective_alpha(0.5, 0.5) - 0.25).abs() < 1e-6);
        assert!((effective_alpha(0.0, 1.0)).abs() < 1e-6);
        assert!((effective_alpha(1.0, 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn encoded_premultiplication_round_trips_through_demultiply() {
        let color = Srgba8 {
            r: 31,
            g: 119,
            b: 180,
            a: 255,
        };
        let stored = color.premultiplied(0.5);
        let back = stored.demultiply();
        assert_eq!(back.a, 128);
        assert!((i32::from(back.r) - 31).abs() <= 1, "r = {}", back.r);
        assert!((i32::from(back.g) - 119).abs() <= 1, "g = {}", back.g);
        assert!((i32::from(back.b) - 180).abs() <= 1, "b = {}", back.b);
    }

    #[test]
    fn transparent_storage_demultiplies_to_transparent_black() {
        assert_eq!(
            PremultipliedSrgb8::TRANSPARENT.demultiply(),
            Srgba8::TRANSPARENT
        );
        let mut row = [0_u8, 0, 0, 0, 10, 20, 30, 128];
        demultiply_encoded_row(&mut row);
        assert_eq!(&row[..4], &[0, 0, 0, 0]);
        assert_eq!(row[7], 128);
    }

    #[test]
    fn linear_premultiplied_division_must_happen_before_encoding() {
        let (stored, naive, correct) = linear_premultiplied_trap();
        assert_eq!(stored, 137);
        assert_eq!(naive, 255);
        assert_eq!(correct, 188);
        assert_ne!(naive, correct);
    }

    #[test]
    fn linear_demultiply_recovers_the_straight_value() {
        let color = LinearRgba {
            r: 0.2,
            g: 0.4,
            b: 0.6,
            a: 0.5,
        };
        let back = color.premultiplied().to_straight_srgb8();
        assert_eq!(back, color.to_srgb8());
    }

    #[test]
    fn premultiplied_linear_alpha_zero_is_transparent() {
        let back = PremultipliedLinear {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }
        .to_straight_srgb8();
        assert_eq!(back, Srgba8::TRANSPARENT);
    }
}
