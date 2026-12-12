//! Target contract: format, colour space, alpha storage and sample counts.
//!
//! This is the single truth for what the final colour target stores. The
//! fragment stage writes `encoded * alpha`, the fixed premultiplied
//! Source-over blend accumulates it and the probe-verified MSAA resolve
//! (24 cases, `ce9bd32:reports/2026-11-15-raw-msaa-resolve-contract.md`) preserves it,
//! so the resolve holds sRGB-encoded **premultiplied** bytes in `Rgba8Unorm`.
//!
//! Every consumer selects its behaviour from this contract instead of
//! hardcoding an assumption: cleared backgrounds ([`clear`]), text compositing
//! ([`text_blend`]), surface presentation and the export boundary
//! ([`export`]). Nothing here creates a second renderer, target or texture,
//! and no module in `render::core` depends on a route, primitive or backend.

/// Format of the ordered route's colour attachments and their single-sample
/// resolve.
///
/// The resolve is the final colour result every consumer reads. This is not
/// an sRGB format, so fragment stages write sRGB-encoded bytes themselves and
/// a consumer must not encode them again.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Sample count of the ordered route's colour and depth attachments.
pub const SAMPLE_COUNT: u32 = 4;

/// How a final colour target stores its alpha channel.
///
/// The two variants differ only in whether the stored RGB carries the alpha
/// factor. Both store sRGB-encoded bytes; neither stores linear light. The
/// build pins the ordered route's resolve to [`Self::PremultipliedEncoded`];
/// the straight variant stays so the export boundary can describe and reject
/// the other storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRepresentation {
    /// Stored RGB is the authored colour, stored alpha is coverage.
    ///
    /// The fragment stage writes `encoded`, the blend is straight Source-over
    /// and the MSAA resolve averages the four samples per channel.
    StraightEncoded,
    /// Stored RGB is the authored colour scaled by coverage.
    ///
    /// The fragment stage writes `encoded * alpha`, the blend is premultiplied
    /// Source-over and the MSAA resolve averages the four samples per channel,
    /// which leaves the resolved RGB premultiplied.
    PremultipliedEncoded,
}

impl ColorRepresentation {
    /// Whether the stored RGB is the authored colour without an alpha factor.
    pub const fn is_straight(self) -> bool {
        matches!(self, Self::StraightEncoded)
    }

    /// Whether the stored RGB carries the alpha factor.
    pub const fn is_premultiplied(self) -> bool {
        matches!(self, Self::PremultipliedEncoded)
    }
}

/// Representation the final colour target stores in this build.
///
/// The fragment stage writes `encoded * alpha` and the probe-verified MSAA
/// resolve preserves it, so the value is
/// [`ColorRepresentation::PremultipliedEncoded`]; every consumer reads the
/// representation from [`FinalColorTarget`] rather than this constant.
pub const DEFAULT_REPRESENTATION: ColorRepresentation = ColorRepresentation::PremultipliedEncoded;

/// The single final colour result every consumer reads.
///
/// This is a description, not an allocation: the texture itself is owned by
/// the route's attachment set and lives for as long as that route's size
/// does.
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
        COLOR_FORMAT
    }

    /// Bytes one tightly packed RGBA8 image of this target needs.
    pub const fn rgba_bytes(self) -> u64 {
        self.width as u64 * self.height as u64 * 4
    }

    /// Clear value for a straight sRGB8 background.
    ///
    /// Delegates to [`clear::encoded_clear`] so a caller cannot invent a
    /// second background rule. A zero-alpha background clears to all zeroes,
    /// which is what keeps the MSAA resolve's division defined.
    pub fn clear(self, background_srgb8: [u8; 4]) -> wgpu::Color {
        super::clear::encoded_clear(background_srgb8)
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
