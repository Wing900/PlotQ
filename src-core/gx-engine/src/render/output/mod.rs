//! Shared final-colour contract for text, surface, offscreen and export.
//!
//! The ordered MSAA depth route resolves into one `Rgba8Unorm` texture. That
//! texture is the single final colour result this module describes. Text draws
//! into it, the window bridge presents it, the offscreen path reads it back and
//! the export path converts it. Nothing here creates a second renderer, a
//! second target or an extra fullscreen copy.
//!
//! # Why a contract module
//!
//! Four consumers used to disagree about what a stored byte means. The bridge
//! assumed premultiplied encoded bytes, the export path divided by alpha, and
//! the text pass assumed an sRGB target. [`ColorRepresentation`] is the one
//! value that settles the question, and every consumer selects its behaviour
//! from it instead of hardcoding an assumption:
//!
//! | target | format | colour space | alpha | written by |
//! |---|---|---|---|---|
//! | depth MSAA colour | `Rgba8Unorm` | sRGB-encoded | [`ColorRepresentation`] | line/curve/dash fragment |
//! | depth resolve (final) | `Rgba8Unorm` | sRGB-encoded | [`ColorRepresentation`] | MSAA resolve |
//! | offscreen sRGB resolve | `Rgba8UnormSrgb` | hardware sRGB | opaque | legacy line pass |
//! | window surface | `Rgba8UnormSrgb` / `Bgra8UnormSrgb` | hardware sRGB | [`ColorRepresentation`] | present bridge |
//!
//! # The representation in force
//!
//! The depth route's resolve stores sRGB-encoded **premultiplied** bytes. The
//! fragment stage writes `encoded * alpha`, the fixed premultiplied
//! Source-over blend accumulates it, and the probe-verified MSAA resolve
//! (`reports/2026-11-15-raw-msaa-resolve-contract.md`, 24 cases, no alpha
//! division) preserves it.
//!
//! [`crate::render::depth::DEPTH_COLOR_REPRESENTATION`] is the single truth;
//! [`DEFAULT_REPRESENTATION`] delegates to it, so Text, Present and Export
//! follow one value with no second edit and no choice to flip later.
//!
//! # Encoding exactly once
//!
//! The depth route writes encoded bytes because its target is not an sRGB
//! format. Every consumer therefore has one job: put the same byte on screen
//! or in a file without encoding it a second time.
//!
//! - [`FinalColorTarget::is_srgb_format`] decides which bridge entry point a
//!   surface needs. An sRGB surface decodes to linear in the shader and lets
//!   the hardware encode once; a non-sRGB surface copies the byte.
//! - [`straight_rgba`] is the export boundary. It selects its conversion from
//!   [`ExportMode::for_representation`], so a straight target is validated and
//!   copied while a premultiplied target is divided by alpha exactly once.
//!
//! # Text
//!
//! glyphon blends with a fixed `ALPHA_BLENDING` (`SrcAlpha`/
//! `OneMinusSrcAlpha`) over the premultiplied resolve. The glyph vertex
//! colour stays encoded straight ([`TextBlend`]'s `Web` atlas mode), the
//! hardware multiplies the source by its alpha and writes the correct
//! premultiplied Source-over result into the target, so text composites over
//! strokes with no CPU premultiply and no conversion pass.

mod export;
mod text_blend;

pub use export::{ExportMode, OutputError, straight_rgba, straight_texel};
pub use text_blend::{TextBlend, TextColorSpace};

use crate::render::depth::{DEPTH_COLOR_FORMAT, DEPTH_COLOR_REPRESENTATION, encoded_clear};

/// How a final colour target stores its alpha channel.
///
/// Defined in [`crate::render::core::target::contract`], a leaf contract the
/// depth route names without depending on this module; re-exported here so
/// consumers keep the `render::output::ColorRepresentation` path.
pub use crate::render::core::target::contract::ColorRepresentation;

/// Representation the final colour target stores in this build.
///
/// Delegates to [`crate::render::depth::DEPTH_COLOR_REPRESENTATION`], the
/// single truth the depth route defined. The fragment stage writes
/// `encoded * alpha` and the probe-verified MSAA resolve preserves it, so the
/// value is [`ColorRepresentation::PremultipliedEncoded`]; every consumer
/// reads the representation from [`FinalColorTarget`] rather than this
/// constant.
pub const DEFAULT_REPRESENTATION: ColorRepresentation = DEPTH_COLOR_REPRESENTATION;

/// The single final colour result every consumer reads.
///
/// This is a description, not an allocation: the texture itself is owned by
/// the depth route ([`crate::render::depth::DepthTargets`]) and lives for as
/// long as that route's size does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinalColorTarget {
    width: u32,
    height: u32,
    representation: ColorRepresentation,
}

impl FinalColorTarget {
    /// Describe the final target at one physical size, using
    /// [`DEFAULT_REPRESENTATION`].
    pub const fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            representation: DEFAULT_REPRESENTATION,
        }
    }

    /// Describe the final target at one physical size and representation.
    pub const fn with_representation(
        width: u32,
        height: u32,
        representation: ColorRepresentation,
    ) -> Self {
        Self {
            width,
            height,
            representation,
        }
    }

    /// Width in physical pixels.
    pub const fn width(self) -> u32 {
        self.width
    }

    /// Height in physical pixels.
    pub const fn height(self) -> u32 {
        self.height
    }

    /// Texture format of the stored bytes.
    pub const fn format(self) -> wgpu::TextureFormat {
        DEPTH_COLOR_FORMAT
    }

    /// Bytes one tightly packed RGBA8 image of this target needs.
    pub const fn rgba_bytes(self) -> u64 {
        self.width as u64 * self.height as u64 * 4
    }

    /// Clear value for a straight sRGB8 background.
    ///
    /// Delegates to the depth route's own clear so a caller cannot invent a
    /// second background rule. A zero-alpha background clears to all zeroes,
    /// which is what keeps the MSAA resolve's division defined.
    pub fn clear(self, background_srgb8: [u8; 4]) -> wgpu::Color {
        encoded_clear(background_srgb8)
    }

    /// Whether a surface format applies the hardware sRGB encode.
    ///
    /// An sRGB surface needs the decoding bridge entry point; a non-sRGB
    /// surface needs the copying one.
    pub const fn is_srgb_format(format: wgpu::TextureFormat) -> bool {
        matches!(
            format,
            wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
        )
    }

    /// How the stored alpha channel is represented.
    ///
    /// Text blend, present and export select their behaviour from this value.
    pub const fn representation(self) -> ColorRepresentation {
        self.representation
    }

    /// Whether the stored bytes are straight rather than premultiplied.
    ///
    /// Delegates to [`Self::representation`] so a consumer reads the contract
    /// instead of assuming it.
    pub const fn stores_straight(self) -> bool {
        self.representation.is_straight()
    }

    /// Whether the stored RGB carries the alpha factor.
    ///
    /// Delegates to [`Self::representation`] so a consumer reads the contract
    /// instead of assuming it.
    pub const fn stores_premultiplied(self) -> bool {
        self.representation.is_premultiplied()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ColorRepresentation, DEFAULT_REPRESENTATION, FinalColorTarget, TextBlend, TextColorSpace,
    };

    #[test]
    fn final_target_reports_the_depth_resolve_format() {
        let target = FinalColorTarget::new(800, 600);
        assert_eq!(target.format(), wgpu::TextureFormat::Rgba8Unorm);
        assert_eq!(target.rgba_bytes(), 800 * 600 * 4);
        assert_eq!(target.representation(), DEFAULT_REPRESENTATION);
        assert_eq!(
            target.representation(),
            crate::render::depth::DEPTH_COLOR_REPRESENTATION
        );
        assert!(target.stores_premultiplied());
        assert!(!target.stores_straight());
    }

    #[test]
    fn a_premultiplied_target_reports_premultiplied() {
        let target = FinalColorTarget::with_representation(
            800,
            600,
            ColorRepresentation::PremultipliedEncoded,
        );
        assert_eq!(
            target.representation(),
            ColorRepresentation::PremultipliedEncoded
        );
        assert!(!target.stores_straight());
        assert_eq!(target.format(), wgpu::TextureFormat::Rgba8Unorm);
    }

    #[test]
    fn the_default_representation_is_premultiplied_encoded() {
        assert_eq!(
            DEFAULT_REPRESENTATION,
            ColorRepresentation::PremultipliedEncoded
        );
        assert!(DEFAULT_REPRESENTATION.is_premultiplied());
        assert!(!DEFAULT_REPRESENTATION.is_straight());
        assert_eq!(
            DEFAULT_REPRESENTATION,
            crate::render::depth::DEPTH_COLOR_REPRESENTATION,
            "the default delegates to the depth route's single truth"
        );
    }

    #[test]
    fn only_srgb_surface_formats_use_the_decoding_bridge() {
        assert!(FinalColorTarget::is_srgb_format(
            wgpu::TextureFormat::Rgba8UnormSrgb
        ));
        assert!(FinalColorTarget::is_srgb_format(
            wgpu::TextureFormat::Bgra8UnormSrgb
        ));
        assert!(!FinalColorTarget::is_srgb_format(
            wgpu::TextureFormat::Rgba8Unorm
        ));
    }

    #[test]
    fn an_opaque_background_clears_to_its_straight_bytes() {
        let clear = FinalColorTarget::new(4, 4).clear([255, 128, 0, 255]);
        assert!((clear.r - 1.0).abs() < 1e-9);
        assert!((clear.g - 128.0 / 255.0).abs() < 1e-9);
        assert!((clear.a - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_transparent_background_clears_to_zero() {
        let clear = FinalColorTarget::new(4, 4).clear([255, 128, 0, 0]);
        assert_eq!((clear.r, clear.g, clear.b, clear.a), (0.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn text_is_encoded_straight_over_a_premultiplied_target() {
        let blend = TextBlend::for_representation(DEFAULT_REPRESENTATION);
        assert_eq!(blend, TextBlend::PREMULTIPLIED_ENCODED);
        assert_eq!(blend.color_space(), TextColorSpace::SrgbEncoded);
        assert!(
            !blend.premultiplies(),
            "glyphon's fixed blend multiplies the source by alpha in hardware"
        );
        assert_eq!(blend.needs_conversion_pass(), None);
    }
}
