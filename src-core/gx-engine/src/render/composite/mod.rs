//! Ordered Source-over compositing of artist coverage (C04, experimental).
//!
//! Review status: prototype only. Alpha resolution, sample-union reference,
//! color/export semantics and the proposed pass lifecycle have blocking issues;
//! see reports/2026-11-12-c04-parallel-review.md. Product transparency stays off.
//!
//! The route consumes the single-channel coverage target produced by
//! `render::coverage` and turns it into colour, exactly once per artist:
//!
//! ```text
//! for each artist in submission order:
//!     clear coverage, rasterize the artist's existing geometry, resolve
//!     composite: src = color * (artist_alpha * coverage), Source-over
//! ```
//!
//! Two invariants make this different from simply switching the stroke
//! pipelines to alpha blending:
//!
//! 1. the artist alpha is applied once, in the composite shader, to a coverage
//!    value that is already a per-sample union, so overlapping body, join and
//!    cap primitives cannot compound it;
//! 2. layer order is explicit and preserved; each layer is one Source-over step
//!    over the accumulated target.
//!
//! Colour handling is spelled out in `composite/blend.rs`: the uniform carries
//! linear-light straight colour, the shader premultiplies once, the target
//! blends premultiplied linear light, and the readback/export contract is
//! straight sRGB8. Blending on an sRGB target happens in linear light, which
//! differs from the Agg reference for any alpha below 1; the module exposes
//! [`BlendSpace`] and the reference implementation instead of claiming the two
//! are equal.
//!
//! Nothing here reads pixels back, presents or creates per-frame resources.

mod blend;
mod layer;
mod reference;
mod stats;

#[cfg(feature = "gpu")]
mod gpu;

// The composite stage consumes coverage targets; the alias keeps every
// submodule's path to them identical (and independent of nesting depth).
pub(crate) use super::coverage;

pub use blend::{
    BlendSpace, LinearRgba, PremultipliedRgba, Srgba8, composite_sample, effective_alpha,
    linear_to_srgb_byte, linear_to_srgb_f32, source_over, srgb_to_linear_byte, srgb_to_linear_f32,
};
pub use layer::{
    ArtistId, ArtistLayer, Background, CompositePlan, GeometryKind, MAX_ARTISTS_PER_FRAME,
    SkipReason,
};
pub use reference::{
    agg_mult_cover, agg_source_over, composite_parts_once, composite_parts_repeated, union_coverage,
};
pub use stats::CompositeStats;

#[cfg(feature = "gpu")]
pub use gpu::{
    COMPOSITE_UNIFORM_BYTES, COMPOSITE_UNIFORM_STRIDE, CompositeBinding, CompositePipelines,
    CompositeUniforms, MAX_COMPOSITE_LAYERS,
};

/// Composite plan, colour protocol and GPU resource errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompositeError {
    /// An artist alpha was NaN or infinite.
    InvalidAlpha,
    /// The plan exceeded [`MAX_ARTISTS_PER_FRAME`].
    TooManyArtists {
        /// Maximum accepted layer count.
        limit: usize,
    },
    /// Two layers used the same artist identity.
    DuplicateArtist {
        /// Duplicated identity.
        id: u64,
    },
    /// A uniform slot outside the ring was requested.
    UniformSlot {
        /// Requested slot index.
        slot: u32,
        /// Ring capacity in layers.
        capacity: u32,
    },
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
}

impl std::fmt::Display for CompositeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAlpha => write!(f, "artist alpha must be finite"),
            Self::TooManyArtists { limit } => {
                write!(f, "composite plan exceeds {limit} artists")
            }
            Self::DuplicateArtist { id } => write!(f, "duplicate artist id {id}"),
            Self::UniformSlot { slot, capacity } => write!(
                f,
                "composite uniform slot {slot} is outside the ring capacity {capacity}"
            ),
            Self::Pipeline(message) => write!(f, "composite pipeline failed: {message}"),
        }
    }
}

impl std::error::Error for CompositeError {}
