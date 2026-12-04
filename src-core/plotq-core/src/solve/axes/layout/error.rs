//! Typed errors of the chart-axis layout pipeline.
//!
//! Every failure the layout can report carries a machine-readable shape:
//! an upstream measurement failure keeps its human reason, and a broken
//! internal invariant names the invariant with the two lengths that
//! disagreed. Bare-string invariant failures are forbidden; a string reason
//! is legal only for failures that originate outside this module (the shared
//! locator, formatter, transform or text service).

/// Failure of one layout step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// A label measurement failed upstream (locator, formatter, transform or
    /// the text service). `reason` is the upstream human-readable message.
    Measure {
        /// Upstream failure message.
        reason: String,
    },
    /// An internal length invariant broke while assembling the product.
    ///
    /// `expected` is the length of the anchor sequence (the located ticks)
    /// and `actual` the first sequence that disagreed with it. The product is
    /// never assembled from misaligned sequences; the solve fails instead.
    InternalInvariant {
        /// Which axis's pipeline detected the misalignment.
        axis: crate::solve::axes::AxisName,
        /// Which stage of the pipeline the misalignment was found at.
        stage: &'static str,
        /// Length of the anchor sequence (the located ticks).
        expected: usize,
        /// Length of the sequence that disagreed.
        actual: usize,
    },
}

impl LayoutError {
    /// Wrap an upstream measurement failure reason.
    pub fn measure(reason: impl Into<String>) -> Self {
        Self::Measure {
            reason: reason.into(),
        }
    }

    /// Report a broken length invariant on one axis's assembly.
    pub fn internal_invariant(
        axis: crate::solve::axes::AxisName,
        stage: &'static str,
        expected: usize,
        actual: usize,
    ) -> Self {
        Self::InternalInvariant {
            axis,
            stage,
            expected,
            actual,
        }
    }
}

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Measure { reason } => write!(f, "label measurement failed: {reason}"),
            Self::InternalInvariant {
                axis,
                stage,
                expected,
                actual,
            } => write!(
                f,
                "internal invariant violated on the {axis} axis at {stage}: expected aligned length {expected}, found {actual}"
            ),
        }
    }
}

impl std::error::Error for LayoutError {}
