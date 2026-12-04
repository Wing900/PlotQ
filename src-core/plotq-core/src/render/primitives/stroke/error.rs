//! Typed failures shared by preparation and rendering.
use crate::draw::frame::FrameError;
use crate::model::PathError;
use crate::render::core::memory::arena::ArenaError;
use crate::solve::TransformError;
use std::fmt;

use super::frame::LineRendererInstance;
use super::pipeline::LineTargetInfo;

/// Typed failures from the GPU line route.
#[derive(Debug)]
pub enum LineError {
    /// A requested capability is outside the first-version scope.
    Unsupported {
        /// Stable capability name used in diagnostics.
        feature: &'static str,
    },
    /// The first version supports opaque colors only.
    UnsupportedTransparency,
    /// A configuration value is outside its documented domain.
    InvalidConfiguration {
        /// Stable parameter name used in diagnostics.
        name: &'static str,
    },
    /// The prepared target and pipeline sample counts do not match.
    TargetMismatch {
        /// Pipeline sample count.
        expected: u32,
        /// Actual target sample count.
        actual: u32,
    },
    /// Anchor/local encoding cannot meet the declared pixel error budget.
    PrecisionBudgetExceeded {
        /// Estimated component error in display pixels.
        error_px: f64,
        /// Configured maximum error in display pixels.
        budget_px: f64,
    },
    /// A logical count or byte budget would be exceeded.
    LimitExceeded {
        /// Resource or logical array name.
        resource: &'static str,
        /// Required value.
        required: u64,
        /// Configured or device limit.
        limit: u64,
    },
    /// A fallible CPU allocation at the PlotQ boundary failed.
    AllocationFailed,
    /// A frame plan was overtaken by a later prepare call.
    StaleFramePlan {
        /// Frame id carried by the plan.
        prepared: u64,
        /// Current renderer frame id.
        current: u64,
    },
    /// The plan was prepared by a different renderer instance.
    ///
    /// Instances are process-local counter values, so two renderers with the
    /// same frame id and target size still reject each other's plans.
    PlanInstanceMismatch {
        /// Instance stored in the plan.
        prepared: LineRendererInstance,
        /// Instance that received the plan.
        current: LineRendererInstance,
    },
    /// The plan was prepared for a different physical target size.
    PlanTargetMismatch {
        /// Target stored in the plan.
        prepared: LineTargetInfo,
        /// Current renderer target.
        current: LineTargetInfo,
    },
    /// The experimental alpha entry received an alpha outside `0..=1`.
    InvalidAlpha {
        /// Rejected alpha.
        alpha: f32,
    },
    /// A plan prepared for experimental alpha reached the opaque encoder.
    ///
    /// Such a plan must be encoded per slot through the coverage interface, so
    /// its alpha is never silently dropped by the single opaque pass.
    ExperimentalFrameRequiresCoverage,
    /// A draw position was outside the plan's ordered slot list.
    SlotIndexOutOfRange {
        /// Requested draw position.
        index: usize,
        /// Number of ordered slots in the plan.
        len: usize,
    },
    /// Frame slot metadata validation failed.
    Frame(FrameError),
    /// Shader or render-pipeline validation failed.
    Pipeline(String),
    /// The f64 data-to-display transform rejected the view or a point.
    Transform(TransformError),
    /// The open-path command model rejected the input.
    Path(PathError),
    /// The shared GPU arena rejected a reserve or lease request.
    Arena(ArenaError),
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { feature } => {
                write!(
                    f,
                    "GPU line feature is unsupported in this version: {feature}"
                )
            }
            Self::UnsupportedTransparency => write!(
                f,
                "GPU line first version supports opaque color only (alpha = 1)"
            ),
            Self::InvalidConfiguration { name } => {
                write!(f, "invalid GPU line configuration: {name}")
            }
            Self::TargetMismatch { expected, actual } => write!(
                f,
                "GPU line sample count mismatch: pipeline {expected}, target {actual}"
            ),
            Self::PrecisionBudgetExceeded {
                error_px,
                budget_px,
            } => write!(
                f,
                "GPU line precision budget exceeded: estimated {error_px} px > {budget_px} px"
            ),
            Self::LimitExceeded {
                resource,
                required,
                limit,
            } => write!(
                f,
                "GPU line {resource} limit exceeded: required {required}, limit {limit}"
            ),
            Self::AllocationFailed => write!(f, "GPU line CPU allocation failed"),
            Self::StaleFramePlan { prepared, current } => write!(
                f,
                "GPU line frame plan is stale: prepared frame {prepared}, current frame {current}"
            ),
            Self::PlanInstanceMismatch { prepared, current } => write!(
                f,
                "GPU line plan belongs to {prepared}, current renderer is {current}"
            ),
            Self::PlanTargetMismatch { prepared, current } => write!(
                f,
                "GPU line plan target {}x{} does not match current {}x{}",
                prepared.width, prepared.height, current.width, current.height
            ),
            Self::InvalidAlpha { alpha } => {
                write!(f, "GPU line experimental alpha {alpha} is outside 0..=1")
            }
            Self::ExperimentalFrameRequiresCoverage => write!(
                f,
                "GPU line plan was prepared for experimental alpha and requires per-slot coverage encoding"
            ),
            Self::SlotIndexOutOfRange { index, len } => {
                write!(f, "GPU line draw position {index} is outside {len} slots")
            }
            Self::Frame(error) => write!(f, "GPU line frame metadata: {error}"),
            Self::Pipeline(message) => write!(f, "GPU line pipeline validation failed: {message}"),
            Self::Transform(error) => write!(f, "GPU line view transform: {error}"),
            Self::Path(error) => write!(f, "GPU curve path: {error}"),
            Self::Arena(error) => write!(f, "GPU line arena: {error}"),
        }
    }
}

impl std::error::Error for LineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transform(error) => Some(error),
            Self::Path(error) => Some(error),
            Self::Frame(error) => Some(error),
            Self::Arena(error) => Some(error),
            _ => None,
        }
    }
}

impl From<TransformError> for LineError {
    fn from(error: TransformError) -> Self {
        Self::Transform(error)
    }
}

impl From<PathError> for LineError {
    fn from(error: PathError) -> Self {
        Self::Path(error)
    }
}

impl From<FrameError> for LineError {
    fn from(error: FrameError) -> Self {
        Self::Frame(error)
    }
}

impl From<ArenaError> for LineError {
    fn from(error: ArenaError) -> Self {
        Self::Arena(error)
    }
}
