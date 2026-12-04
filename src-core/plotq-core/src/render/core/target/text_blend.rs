//! Text blend contract on the final colour target.
//!
//! The pipeline is fixed: the glyph vertex colour arrives as authored
//! sRGB-encoded **straight** bytes (`ColorMode::Web`), glyphon's pipeline is
//! fixed at `BlendState::ALPHA_BLENDING` (`SrcAlpha` / `OneMinusSrcAlpha`) and
//! the destination is the premultiplied resolve. The hardware multiplies the
//! straight source by its own alpha before writing, so the blend writes exactly
//! the premultiplied Source-over the stroke pass uses. Text composites over
//! strokes correctly with no CPU premultiply and no conversion pass.
//!
//! [`TextBlend`] records that contract as code. The one convention in force,
//! selected from the target's [`ColorRepresentation`], reports
//! `premultiplies() == false` (the hardware does the multiply) and
//! `needs_conversion_pass() == None`.
//!
//! # The one hazard
//!
//! glyphon's `ColorMode::Accurate` (its default) decodes the vertex colour from
//! sRGB to linear before the fragment stage. The final target here is
//! `Rgba8Unorm` holding **encoded** bytes, so the colour must stay encoded and
//! [`TextBlend::color_mode`] selects `ColorMode::Web`, which stores the
//! authored sRGB colour unchanged.
//!
//! # Cost
//!
//! Zero. The atlas mode is a constructor argument; the blend state is glyphon's
//! own fixed value. There is no pass, no copy and no per-frame work.

use super::contract::ColorRepresentation;

/// Colour space the stored bytes live in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextColorSpace {
    /// sRGB-encoded bytes, the depth route's storage.
    SrgbEncoded,
    /// Linear light, which only an sRGB-format target would hold.
    Linear,
}

/// How text composites onto the final colour target.
///
/// The `premultiplied` flag names the **destination** convention the blend
/// writes into, so [`TextBlend::PREMULTIPLIED_ENCODED`] is the convention for a
/// premultiplied target. It does not mean the glyph colour is premultiplied on
/// the CPU: glyphon's fixed `ALPHA_BLENDING` multiplies the straight source by
/// its alpha in hardware, which is why [`Self::premultiplies`] is `false` for
/// every convention here and [`Self::needs_conversion_pass`] is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextBlend {
    space: TextColorSpace,
    premultiplied: bool,
}

impl TextBlend {
    /// Straight Source-over on encoded bytes, over a straight target.
    pub const STRAIGHT_ENCODED: Self = Self {
        space: TextColorSpace::SrgbEncoded,
        premultiplied: false,
    };

    /// Straight source, hardware alpha multiply, into a premultiplied target.
    ///
    /// This is the convention the depth route's resolve is pinned to. The
    /// glyph colour reaches the pipeline as authored encoded straight bytes and
    /// the fixed `ALPHA_BLENDING` writes the correct premultiplied result.
    pub const PREMULTIPLIED_ENCODED: Self = Self {
        space: TextColorSpace::SrgbEncoded,
        premultiplied: true,
    };

    /// The convention that matches how the target stores its alpha channel.
    ///
    /// Both arms keep the colour encoded, because the target is `Rgba8Unorm`
    /// holding sRGB-encoded bytes. They differ only in the destination the
    /// fixed blend writes into.
    pub const fn for_representation(representation: ColorRepresentation) -> Self {
        match representation {
            ColorRepresentation::StraightEncoded => Self::STRAIGHT_ENCODED,
            ColorRepresentation::PremultipliedEncoded => Self::PREMULTIPLIED_ENCODED,
        }
    }

    /// Colour space the glyph colour is delivered in.
    pub const fn color_space(self) -> TextColorSpace {
        self.space
    }

    /// Whether the CPU premultiplies the glyph colour before blending.
    ///
    /// Always `false`: glyphon's fixed `ALPHA_BLENDING` multiplies the straight
    /// source by its alpha in hardware, for either destination convention.
    pub const fn premultiplies(self) -> bool {
        false
    }

    /// Whether the destination is a premultiplied target.
    pub const fn writes_premultiplied(self) -> bool {
        self.premultiplied
    }

    /// The glyphon atlas colour mode that matches this convention.
    ///
    /// `Web` keeps the authored sRGB colour, which is what an encoded target
    /// needs. `Accurate` would decode it to linear first and store a byte the
    /// bridge would then decode a second time.
    ///
    /// Compiled only with `gpu-text`, because `glyphon` is the feature that
    /// brings it in. A build without text still carries the convention value;
    /// it just has no atlas to configure.
    #[cfg(feature = "gpu-text")]
    pub const fn color_mode(self) -> glyphon::ColorMode {
        match self.space {
            TextColorSpace::SrgbEncoded => glyphon::ColorMode::Web,
            TextColorSpace::Linear => glyphon::ColorMode::Accurate,
        }
    }

    /// Extra conversion pass this convention would need, or `None`.
    ///
    /// Always `None` for the encoded conventions: glyphon's fixed blend does
    /// the source-alpha multiply in hardware, so no representation of the
    /// final target costs a pass or a fullscreen copy. The accessor exists so
    /// the "no extra fullscreen copy" rule is checkable rather than asserted
    /// in prose.
    pub const fn needs_conversion_pass(self) -> Option<&'static str> {
        match self.space {
            TextColorSpace::SrgbEncoded => None,
            TextColorSpace::Linear => Some("linear text colour needs a conversion pass"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TextBlend, TextColorSpace};
    use crate::render::core::target::contract::{ColorRepresentation, DEFAULT_REPRESENTATION};

    #[test]
    fn the_premultiplied_convention_needs_no_conversion_pass() {
        let blend = TextBlend::for_representation(ColorRepresentation::PremultipliedEncoded);
        assert_eq!(blend, TextBlend::PREMULTIPLIED_ENCODED);
        assert_eq!(blend.color_space(), TextColorSpace::SrgbEncoded);
        assert!(
            !blend.premultiplies(),
            "glyphon's fixed ALPHA_BLENDING multiplies the source in hardware"
        );
        assert!(blend.writes_premultiplied());
        assert_eq!(blend.needs_conversion_pass(), None);
    }

    #[cfg(feature = "gpu-text")]
    #[test]
    fn an_encoded_convention_selects_the_web_colour_mode() {
        assert_eq!(
            TextBlend::STRAIGHT_ENCODED.color_mode(),
            glyphon::ColorMode::Web
        );
        assert_eq!(
            TextBlend::PREMULTIPLIED_ENCODED.color_mode(),
            glyphon::ColorMode::Web
        );
    }

    #[test]
    fn the_default_target_selects_the_premultiplied_convention() {
        let blend = TextBlend::for_representation(DEFAULT_REPRESENTATION);
        assert_eq!(blend, TextBlend::PREMULTIPLIED_ENCODED);
        assert_eq!(blend.needs_conversion_pass(), None);
    }

    #[test]
    fn the_straight_convention_matches_a_straight_target() {
        let blend = TextBlend::for_representation(ColorRepresentation::StraightEncoded);
        assert_eq!(blend, TextBlend::STRAIGHT_ENCODED);
        assert!(!blend.writes_premultiplied());
        assert_eq!(blend.needs_conversion_pass(), None);
    }

    #[test]
    fn no_convention_premultiplies_on_the_cpu() {
        for representation in [
            ColorRepresentation::StraightEncoded,
            ColorRepresentation::PremultipliedEncoded,
        ] {
            let blend = TextBlend::for_representation(representation);
            assert!(!blend.premultiplies(), "the hardware owns the multiply");
            assert_eq!(blend.needs_conversion_pass(), None);
        }
    }
}
