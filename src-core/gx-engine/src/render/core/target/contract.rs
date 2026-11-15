//! How a final colour target stores its alpha channel.
//!
//! This is a leaf contract: the depth route names it for its resolve, the
//! output contract names it for consumers, and neither module needs the other
//! to reference the type. [`crate::render::depth::DEPTH_COLOR_REPRESENTATION`]
//! remains the single truth for the representation in force;
//! [`crate::render::output`] re-exports the type so existing consumer paths
//! keep compiling.

/// How the final colour target stores its alpha channel.
///
/// The two variants differ only in whether the stored RGB carries the alpha
/// factor. Both store sRGB-encoded bytes; neither stores linear light. The
/// build pins the depth route's resolve to [`Self::PremultipliedEncoded`]; the
/// straight variant stays so the export boundary can describe and reject the
/// other storage.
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
