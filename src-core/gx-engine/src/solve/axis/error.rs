use std::fmt;

/// Recoverable failures while locating or formatting linear-axis ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisError {
    /// One or both view endpoints are NaN or infinite.
    NonFiniteRange,
    /// The finite endpoints have a non-finite difference.
    NonFiniteSpan,
    /// A formatter input location is NaN or infinite.
    NonFiniteTick {
        /// Index in the caller-supplied location slice.
        index: usize,
    },
    /// A locator or formatter parameter is outside its supported domain.
    InvalidParameter {
        /// Name of the rejected parameter.
        name: &'static str,
    },
    /// The configured tick-count ceiling would be exceeded.
    TickLimitExceeded {
        /// Maximum accepted tick count.
        limit: usize,
    },
    /// The requested vector cannot be represented in the address space.
    CapacityOverflow {
        /// Allocation whose entry/byte count overflowed.
        operation: &'static str,
    },
    /// The allocator could not reserve a checked, representable vector.
    Allocation {
        /// Allocation that failed without publishing a partial result.
        operation: &'static str,
    },
    /// A decimal power, normalized value or formatting precision is not
    /// representable within the module's documented f64 limits.
    NumericLimit {
        /// Operation that could not be represented.
        operation: &'static str,
    },
}

impl fmt::Display for AxisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteRange => write!(f, "axis view endpoints must be finite"),
            Self::NonFiniteSpan => write!(f, "axis view span must be finite"),
            Self::NonFiniteTick { index } => {
                write!(f, "tick location at index {index} is not finite")
            }
            Self::InvalidParameter { name } => write!(f, "invalid axis parameter: {name}"),
            Self::TickLimitExceeded { limit } => {
                write!(f, "axis tick count exceeds the supported limit of {limit}")
            }
            Self::CapacityOverflow { operation } => {
                write!(f, "axis capacity overflow during {operation}")
            }
            Self::Allocation { operation } => {
                write!(f, "axis allocation failed during {operation}")
            }
            Self::NumericLimit { operation } => {
                write!(f, "axis numeric limit reached during {operation}")
            }
        }
    }
}

impl std::error::Error for AxisError {}
