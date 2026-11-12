//! Per-artist coverage targets and the coverage pass (C04, experimental).
//!
//! Review status: prototype only, not declared by the product renderer. Clip,
//! allocation accounting and the composite integration require corrections;
//! see reports/2026-11-12-c04-parallel-review.md before applying wiring advice.
//!
//! Alpha compositing needs two different operations that the opaque route does
//! not distinguish:
//!
//! 1. inside one artist, overlapping primitives (segment strip, join strip,
//!    Round cap disc, Round join sector) form the *union* of their coverage and
//!    the artist alpha is applied once;
//! 2. between artists, layers are blended in submission order with Source-over.
//!
//! This module owns step 1 only. It rasterizes the existing stroke geometry
//! into a single-channel coverage target whose fragment stage returns the
//! constant `1.0`, so repeated writes to the same sample are idempotent: the
//! stored value is the rasterized sample mask, never a sum of layers. MSAA
//! resolve turns that mask into a 0..1 coverage estimate, which
//! `render::composite` consumes exactly once per artist.
//!
//! The target is `R8Unorm` with the scene's sample count. 8 bits match the
//! 0..255 cover precision of the Agg reference, and one channel keeps the
//! extra bandwidth of the intermediate target small. See `coverage/target.rs`
//! for the byte accounting and `coverage/pool.rs` for the reuse rules.
//!
//! Nothing here reads pixels back, clears the scene target or presents.

mod clip;
mod pass;
mod pool;
mod target;

#[cfg(feature = "gpu")]
mod gpu;

pub use clip::{ClipRect, ScissorRect};
pub use pass::{CoveragePassCounters, CoveragePassDesc};
pub use pool::{AcquireOutcome, CoverageLease, CoveragePool, CoveragePoolStats};
pub use target::{CoverageFormat, CoverageTargetKey, CoverageTargetSpec};

#[cfg(feature = "gpu")]
pub use gpu::{CoveragePipelines, CoverageTargets, CoverageViews, begin_coverage_pass};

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
    /// A clip rectangle contained a non-finite bound.
    InvalidClip,
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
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
            Self::InvalidClip => write!(f, "clip rectangle bounds must be finite"),
            Self::Pipeline(message) => write!(f, "coverage pipeline failed: {message}"),
        }
    }
}

impl std::error::Error for CoverageError {}
