//! Ordered Source-over compositing of artist coverage (C04, experimental).
//!
//! Review status: opt-in building blocks and an opt-in frame executor under
//! `experimental-composite`. Artist alpha, shared clip, uniform slots, the
//! colour/export protocol and the pass sequence are statically checked. The
//! executor is reachable only through the explicit experimental entries
//! `crate::render::OffscreenRenderer::draw_frame_composite`,
//! `crate::render::OffscreenRenderer::export_composite_scene` and
//! `crate::render::SurfaceRenderer::draw_frame_composite`; the ordinary opaque
//! entries keep
//! their single-pass fast path and still reject transparent requests. The
//! recorded C04 workloads were compared frame by frame on a real GPU; formal
//! acceptance remains separate.
//!
//! The route consumes one single-channel coverage target per drawable artist
//! and turns each into colour exactly once:
//!
//! ```text
//! for each entry in frame order:
//!     clear its coverage target, rasterize the existing geometry, resolve
//! clear the encoded scene, then composite every entry in frame order:
//!     src = (encoded color, source_alpha * coverage), Source-over
//! ```
//!
//! The composite draws share one pass; the coverage passes stay per artist so
//! each entry keeps its own union. When the coverage byte budget cannot hold
//! one target per artist, the executor falls back to one reusable target and
//! one composite pass per entry.
//!
//! Two invariants preserve the contract:
//!
//! 1. the source alpha is applied once, in the composite shader, to a coverage
//!    value that is already a per-sample union, so overlapping body, join and
//!    cap primitives cannot compound it;
//! 2. entry order is explicit and preserved; each entry is one Source-over step
//!    over the accumulated target.
//!
//! # Colour and storage
//!
//! The default is Agg-compatible **encoded-byte** Source-over on an
//! `Rgba8Unorm` scene target (`composite/blend.rs` has the full table). The
//! scene target is single-sample: anti-aliasing comes from the coverage
//! attachment, not from the scene attachment, so there is no scene resolve and
//! no ambiguity about which MSAA content survives a pass.
//!
//! The uniform carries encoded straight colour plus the resolved source alpha;
//! the shader premultiplies once. An opaque background stores straight values
//! and needs no readback transform. A transparent background stores encoded
//! premultiplied values and readback divides by alpha in the encoded domain,
//! which is the exact inverse of that storage.
//!
//! The linear-light blend is kept as an explicit experimental model. It is not
//! selected by this module, and the two storage contracts must not be mixed.
//!
//! Nothing here reads pixels back, presents or creates per-frame resources.

mod blend;
mod export;
#[cfg(feature = "gpu")]
mod frame;
mod layer;
#[cfg(feature = "gpu")]
mod present;
mod reference;
mod stats;

#[cfg(feature = "gpu")]
mod gpu;

// The composite stage consumes coverage targets; the alias keeps every
// submodule's path to them identical (and independent of nesting depth).
pub(crate) use super::coverage;

pub use blend::{
    BlendSpace, LinearRgba, PremultipliedLinear, PremultipliedSrgb8, Srgba8, composite_sample,
    demultiply_encoded_row, effective_alpha, linear_premultiplied_trap, linear_to_srgb_byte,
    linear_to_srgb_f32, source_over, srgb_to_linear_byte, srgb_to_linear_f32,
};
pub use export::{ExportError, SceneExportMode, export_straight_rgba, straight_pixel};
#[cfg(feature = "gpu")]
pub use frame::{
    CoverageGeometry, ExecutorConfig, FrameError, FrameReport, FrameSchedule, ResizeAction,
    ScheduledLayer, SlotGeometry, TargetGeometry, TransparentFrameExecutor, resize_action,
    ring_capacity_for,
};
#[cfg(feature = "gpu")]
pub(crate) use frame::{
    ExecutorTarget, build_plan, coverage_sources, ensure_executor, schedule_geometry,
};
pub use layer::{
    ArtistLayer, Background, CompositePlan, GeometryKind, LayerPaint, MAX_ARTISTS_PER_FRAME, Paint,
    PlanEntry, SkipReason,
};
#[cfg(feature = "gpu")]
pub use present::{PresentError, PresentReport, present_supported};
pub use reference::{
    agg_mult_cover, agg_source_over, composite_parts_once, composite_parts_repeated, copy_or_blend,
    coverage_of, union_coverage_masks, union_masks,
};
pub use stats::CompositeStats;

#[cfg(feature = "gpu")]
pub use gpu::{
    COMPOSITE_UNIFORM_BYTES, COMPOSITE_UNIFORM_STRIDE, CompositeBinding, CompositeBindings,
    CompositePipelines, CompositeUniformRing, CompositeUniforms, MAX_COMPOSITE_LAYERS,
    SCENE_FORMAT, check_slot, validate_capacity,
};

/// Composite plan, colour protocol and GPU resource errors.
///
/// Equality is not derived: one variant carries an `f32`. Use pattern matching
/// (`matches!`) in tests instead of comparing whole errors.
#[derive(Debug, Clone)]
pub enum CompositeError {
    /// An artist alpha was NaN or infinite.
    InvalidAlpha,
    /// An artist alpha was finite but outside `0..=1`.
    AlphaOutOfRange {
        /// The rejected alpha.
        alpha: f32,
    },
    /// The plan exceeded [`MAX_ARTISTS_PER_FRAME`].
    TooManyArtists {
        /// Maximum accepted layer count.
        limit: usize,
    },
    /// Two layers used the same caller-assigned frame slot.
    DuplicateSlot {
        /// Duplicated slot.
        slot: u32,
    },
    /// A uniform slot outside the ring was requested.
    UniformSlot {
        /// Requested slot index.
        slot: u32,
        /// Ring capacity in layers.
        capacity: u32,
    },
    /// A ring capacity outside the supported range was requested.
    UniformCapacity {
        /// Requested capacity.
        requested: u32,
        /// Largest supported capacity.
        limit: u32,
    },
    /// The device requires an alignment incompatible with this ring stride.
    UniformAlignment {
        /// Device-required dynamic uniform offset alignment.
        required: u32,
        /// Configured stride in bytes.
        stride: u64,
    },
    /// The scene target was multisampled.
    UnsupportedSceneSamples {
        /// Requested samples per pixel.
        requested: u32,
    },
    /// The scene target format would change the colour contract.
    UnsupportedSceneFormat {
        /// Format name.
        format: &'static str,
    },
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
}

impl std::fmt::Display for CompositeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidAlpha => write!(f, "artist alpha must be finite"),
            Self::AlphaOutOfRange { alpha } => {
                write!(f, "artist alpha {alpha} is outside 0..=1")
            }
            Self::TooManyArtists { limit } => {
                write!(f, "composite plan exceeds {limit} artists")
            }
            Self::DuplicateSlot { slot } => write!(f, "duplicate frame slot {slot}"),
            Self::UniformSlot { slot, capacity } => write!(
                f,
                "composite uniform slot {slot} is outside the ring capacity {capacity}"
            ),
            Self::UniformCapacity { requested, limit } => write!(
                f,
                "composite uniform capacity {requested} is outside 1..={limit}"
            ),
            Self::UnsupportedSceneSamples { requested } => write!(
                f,
                "composite scene target must be single-sample, got {requested}"
            ),
            Self::UniformAlignment { required, stride } => write!(
                f,
                "composite uniform stride {stride} is incompatible with device alignment {required}"
            ),
            Self::UnsupportedSceneFormat { format } => {
                write!(f, "composite scene target must be rgba8unorm, got {format}")
            }
            Self::Pipeline(message) => write!(f, "composite pipeline failed: {message}"),
        }
    }
}

impl std::error::Error for CompositeError {}
