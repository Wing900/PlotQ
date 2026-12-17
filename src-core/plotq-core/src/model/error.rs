use std::fmt;

use super::{LineId, Revision};

/// Recoverable failures at the model input/commit boundary.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelError {
    /// Invalid sample axis, non-finite Y, incompatible length or storage.
    InvalidSamples,
    /// A fixed-length edit exceeded the existing point array.
    InvalidPointRange,
    /// Additional point storage could not be reserved.
    PointAllocationFailed,
    /// X and Y must have equal lengths; broadcasting is not supported here.
    CoordinateLengthMismatch {
        /// Number of X coordinates.
        x: usize,
        /// Number of Y coordinates.
        y: usize,
    },
    /// Width must be finite and nonnegative, measured in typographic points.
    InvalidWidth {
        /// Rejected width.
        value: f64,
    },
    /// An unpremultiplied sRGB RGBA component lies outside finite [0, 1].
    InvalidColorChannel {
        /// RGBA channel index, 0 through 3.
        channel: usize,
        /// Rejected value.
        value: f32,
    },
    /// The caller based its update on an obsolete revision.
    RevisionConflict {
        /// Affected line, unique within its owning session.
        line: LineId,
        /// Revision supplied by the caller.
        expected: Revision,
        /// Current committed revision.
        actual: Revision,
    },
    /// The monotonic commit counter cannot advance without wrapping.
    RevisionExhausted {
        /// Affected line.
        line: LineId,
    },
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSamples => write!(f, "invalid sampled coordinates, buffer type or length"),
            Self::InvalidPointRange => write!(f, "point edit exceeds line length"),
            Self::PointAllocationFailed => write!(f, "cannot reserve line point storage"),
            Self::CoordinateLengthMismatch { x, y } => {
                write!(f, "Line2D coordinate length mismatch: x={x}, y={y}")
            }
            Self::InvalidWidth { value } => {
                write!(f, "Line2D width must be finite and nonnegative: {value}")
            }
            Self::InvalidColorChannel { channel, value } => {
                write!(
                    f,
                    "Line2D RGBA channel {channel} must be finite in [0, 1]: {value}"
                )
            }
            Self::RevisionConflict {
                line,
                expected,
                actual,
            } => write!(
                f,
                "Line2D {} revision conflict: expected {}, actual {}",
                line.value(),
                expected.value(),
                actual.value()
            ),
            Self::RevisionExhausted { line } => {
                write!(f, "Line2D {} commit revision exhausted", line.value())
            }
        }
    }
}

impl std::error::Error for ModelError {}
