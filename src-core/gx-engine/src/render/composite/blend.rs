//! Color protocol and blending math for C04 (experimental).
//!
//! Three representations are kept apart on purpose:
//!
//! | type | encoding | alpha | used by |
//! |---|---|---|---|
//! | [`Srgba8`] | sRGB-encoded bytes | straight | model input, PNG output |
//! | [`LinearRgba`] | linear-light `f32` | straight | composite uniform |
//! | [`PremultipliedRgba`] | linear-light `f32` | premultiplied | GPU blend state |
//!
//! The conversion from sRGB bytes to linear light happens once per artist on
//! the CPU, exactly like the existing stroke uniform encoding
//! (`render/line/resources/encoding.rs` uses the same threshold `0.04045`).
//! The composite shader premultiplies once and writes a premultiplied color, so
//! `BlendState::PREMULTIPLIED_ALPHA_BLENDING` (`One`, `OneMinusSrcAlpha`, `Add`
//! for both color and alpha) implements Source-over:
//!
//! ```text
//! A_out = A_src + A_dst * (1 - A_src)
//! C_out = C_src + C_dst * (1 - A_src)
//! ```
//!
//! `render/composite/reference.rs` also implements the Agg integer path, used as
//! an oracle for the negative tests. The two paths are *not* equivalent: Agg
//! blends sRGB-encoded bytes, the GPU blends linear light. `BlendSpace` makes
//! the choice explicit instead of assuming they agree.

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

/// Linear-light straight RGBA in `0..=1`.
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

/// Linear-light premultiplied RGBA, the GPU blend representation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PremultipliedRgba {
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
/// `Linear` matches the `Rgba8UnormSrgb` target: the GPU decodes the stored
/// sRGB bytes, blends, and re-encodes. `SrgbEncodedByte` matches the Agg
/// reference, which blends the stored bytes directly. They agree only at
/// `alpha = 1`; see the tests for the exact byte deltas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlendSpace {
    /// Blend decoded linear-light values (GPU sRGB target).
    Linear,
    /// Blend sRGB-encoded bytes (Agg reference behaviour).
    SrgbEncodedByte,
}

/// sRGB electro-optical transfer function for one byte.
///
/// Mirrors the branch and threshold used by the stroke uniform encoder, so a
/// solid color produces the same linear value in both routes.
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

/// Quantize a linear value to an sRGB byte the way Agg rounds (`uround`).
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

    /// Fully transparent black, the transparent-background clear value.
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

impl LinearRgba {
    /// Encode back to sRGB bytes with Agg-compatible rounding.
    pub fn to_srgb8(self) -> Srgba8 {
        Srgba8 {
            r: linear_to_srgb_byte(self.r),
            g: linear_to_srgb_byte(self.g),
            b: linear_to_srgb_byte(self.b),
            a: (self.a.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8,
        }
    }

    /// Premultiply the color channels by alpha.
    pub fn premultiplied(self) -> PremultipliedRgba {
        let a = self.a.clamp(0.0, 1.0);
        PremultipliedRgba {
            r: self.r.max(0.0) * a,
            g: self.g.max(0.0) * a,
            b: self.b.max(0.0) * a,
            a,
        }
    }
}

impl PremultipliedRgba {
    /// Fully transparent premultiplied color.
    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    /// Divide out alpha. Alpha zero maps to transparent black.
    pub fn demultiplied(self) -> LinearRgba {
        if self.a <= 0.0 {
            return LinearRgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            };
        }
        LinearRgba {
            r: self.r / self.a,
            g: self.g / self.a,
            b: self.b / self.a,
            a: self.a,
        }
    }

    /// Straight sRGB8 for the readback/export contract.
    pub fn to_srgb8(self) -> Srgba8 {
        self.demultiplied().to_srgb8()
    }
}

/// Premultiplied Source-over.
pub fn source_over(dst: PremultipliedRgba, src: PremultipliedRgba) -> PremultipliedRgba {
    let keep = 1.0 - src.a.clamp(0.0, 1.0);
    PremultipliedRgba {
        r: src.r + dst.r * keep,
        g: src.g + dst.g * keep,
        b: src.b + dst.b * keep,
        a: src.a + dst.a * keep,
    }
}

/// Effective source alpha for one artist: artist alpha times coverage.
///
/// The artist alpha is applied here and nowhere else. Calling this once per
/// pixel is what keeps body/join/cap overlap from compounding.
pub fn effective_alpha(artist_alpha: f32, coverage: f32) -> f32 {
    (artist_alpha.clamp(0.0, 1.0) * coverage.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// Composite one artist sample into an sRGB8 destination.
///
/// `coverage` is the resolved coverage of the artist's geometry in `0..=1`.
/// The destination and the color are straight sRGB8, matching the model and the
/// image contract; the result is straight sRGB8 again.
pub fn composite_sample(
    space: BlendSpace,
    dst: Srgba8,
    color: Srgba8,
    artist_alpha: f32,
    coverage: f32,
) -> Srgba8 {
    let alpha = effective_alpha(artist_alpha, coverage);
    match space {
        BlendSpace::Linear => {
            let src = LinearRgba {
                r: color.to_linear().r,
                g: color.to_linear().g,
                b: color.to_linear().b,
                a: alpha,
            }
            .premultiplied();
            let dst_premul = dst.to_linear().premultiplied();
            source_over(dst_premul, src).to_srgb8()
        }
        BlendSpace::SrgbEncodedByte => {
            let alpha_byte = (alpha * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8;
            super::reference::agg_source_over(dst, color, alpha_byte)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BlendSpace, LinearRgba, PremultipliedRgba, Srgba8, composite_sample, effective_alpha,
        linear_to_srgb_byte, source_over, srgb_to_linear_byte,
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
    fn linear_and_srgb_byte_spaces_differ_at_half_alpha() {
        let dst = Srgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        };
        let color = Srgba8 {
            r: 128,
            g: 128,
            b: 128,
            a: 255,
        };
        let linear = composite_sample(BlendSpace::Linear, dst, color, 0.5, 1.0);
        let srgb = composite_sample(BlendSpace::SrgbEncodedByte, dst, color, 0.5, 1.0);
        // Agg blends the encoded bytes: 191. The GPU decodes, blends and
        // re-encodes: 205. Same inputs, 14/255 apart.
        assert_eq!(srgb.r, 191);
        assert_eq!(linear.r, 205);
        assert!(linear.r > srgb.r);
    }

    #[test]
    fn coverage_scales_source_alpha_once() {
        assert!((effective_alpha(0.5, 0.5) - 0.25).abs() < 1e-6);
        assert!((effective_alpha(0.0, 1.0)).abs() < 1e-6);
        assert!((effective_alpha(1.0, 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn premultiplied_round_trip_recovers_straight_color() {
        let color = LinearRgba {
            r: 0.2,
            g: 0.4,
            b: 0.6,
            a: 0.5,
        };
        let back = color.premultiplied().demultiplied();
        assert!((back.r - color.r).abs() < 1e-6);
        assert!((back.g - color.g).abs() < 1e-6);
        assert!((back.b - color.b).abs() < 1e-6);
        assert!((back.a - color.a).abs() < 1e-6);
    }

    #[test]
    fn source_over_matches_analytic_formula() {
        let dst = PremultipliedRgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        let src = PremultipliedRgba {
            r: 0.3,
            g: 0.0,
            b: 0.0,
            a: 0.5,
        };
        let out = source_over(dst, src);
        assert!((out.a - 0.5).abs() < 1e-6);
        let second = source_over(out, src);
        assert!((second.a - 0.75).abs() < 1e-6);
        assert!((second.r - 0.45).abs() < 1e-6);
    }
}
