//! Per-artist coverage targets and the coverage pass (C04, experimental).
//!
//! Review status: opt-in building blocks under `experimental-composite`.
//! Shared clip, single-sample allocation and transactional texture replacement
//! are statically checked. The frame executor is
//! [`crate::render::composite::TransparentFrameExecutor`]; its only callers are
//! the explicit experimental `draw_frame_composite` entries on
//! `crate::render::OffscreenRenderer` and `crate::render::SurfaceRenderer`. The
//! default opaque entries are unchanged. The recorded C04 workloads were
//! compared frame by frame on a real GPU; formal acceptance remains separate.
//!
//! Alpha compositing needs two different operations that the opaque route does
//! not distinguish:
//!
//! 1. inside one artist, overlapping primitives (segment strip, join strip,
//!    Round cap disc, Round join sector, dash run) form the *union* of their
//!    coverage and the artist alpha is applied once;
//! 2. between artists, layers are blended in submission order with Source-over.
//!
//! This module owns step 1 only. It rasterizes the existing stroke geometry
//! into a single-channel coverage target whose fragment stage returns the
//! constant `1.0`, so every rasterized sample stores the same value: the
//! attachment is a sample mask, never a sum of layers. MSAA resolve turns that
//! mask into a `k / sample_count` coverage estimate, which `render::composite`
//! consumes exactly once per artist.
//!
//! That estimate approximates, and does not reproduce, Agg's 8-bit area
//! coverage. A 4x sample mask only has five distinct values, so a boundary pixel
//! whose true area coverage is 3/8 resolves to 0.5 and can differ from Agg.
//! Interior and exterior pixels agree; boundary pixels need image evidence.
//!
//! # Clip
//!
//! This module resolves no rectangle. It consumes the
//! [`crate::draw::clip::ClipOutcome`] produced for the same ordered slot as the
//! composite pass, so an artist has exactly one clip rule for its coverage, its
//! composite and the opaque stroke route. The scissor is already an integer
//! rect in wgpu framebuffer space and is applied verbatim; no rounding, no
//! pixel-centre comparison.
//!
//! # Allocation
//!
//! The target is `R8Unorm`. The executor keeps a same-key set: one target per
//! drawable layer for the merged composite layout, or one reusable target when
//! the byte budget cannot hold the set. The atlas route instead stacks one
//! full-frame tile per drawable layer into a single target; [`AtlasLayout`] is
//! the device-independent plan for that stack. `sample_count == 1` allocates
//! one texture per target, 4x MSAA allocates an attachment plus a resolve. See
//! `coverage/target.rs` for the byte accounting and `coverage/pool.rs` for what
//! the counters do not measure.
//!
//! Nothing here reads pixels back, clears the scene target or presents.

mod atlas;
mod pass;
mod pool;
mod target;

#[cfg(feature = "gpu")]
mod gpu;

pub use atlas::AtlasLayout;
pub use pass::{CoveragePassCounters, CoveragePassDesc};
pub use pool::{
    AcquireOutcome, CoverageLease, CoveragePool, CoveragePoolStats, DEFAULT_COVERAGE_BUDGET_BYTES,
};
pub use target::{CoverageFormat, CoverageTargetKey, CoverageTargetSpec};

#[cfg(feature = "gpu")]
pub use gpu::{
    CoveragePipelines, CoverageTargets, CoverageViews, begin_coverage_atlas_pass,
    begin_coverage_pass, wgpu_format,
};

/// Coverage target and coverage pass errors.
///
/// Every failure is typed and explicit. A coverage target is never silently
/// resized, downgraded to fewer samples or replaced by an unblended draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverageError {
    /// Width or height is zero.
    InvalidSize,
    /// The requested sample count is outside the supported set.
    UnsupportedSampleCount {
        /// Requested samples per pixel.
        requested: u32,
    },
    /// The requested size exceeds the pool's byte budget.
    BudgetExceeded {
        /// Bytes the target would need.
        required: u64,
        /// Configured budget in bytes.
        budget: u64,
    },
    /// Texture creation failed; the previous allocation remains resident.
    Allocation(String),
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
    /// The resident geometry adapter rejected one frame slot.
    Geometry {
        /// Artist frame slot.
        slot: u32,
        /// Line-route error text.
        message: String,
    },
}

impl std::fmt::Display for CoverageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSize => write!(f, "coverage target width and height must be positive"),
            Self::UnsupportedSampleCount { requested } => {
                write!(f, "unsupported coverage sample count: {requested}")
            }
            Self::BudgetExceeded { required, budget } => write!(
                f,
                "coverage target needs {required} bytes, budget is {budget} bytes"
            ),
            Self::Pipeline(message) => write!(f, "coverage pipeline failed: {message}"),
            Self::Allocation(message) => write!(f, "coverage allocation failed: {message}"),
            Self::Geometry { slot, message } => {
                write!(f, "slot {slot} coverage geometry failed: {message}")
            }
        }
    }
}

impl std::error::Error for CoverageError {}
