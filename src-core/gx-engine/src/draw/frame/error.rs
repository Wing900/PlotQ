//! Typed frame metadata failures.
use std::fmt;

use crate::draw::clip::ClipError;
use crate::draw::order::OrderError;

/// Typed failures from [`super::plan_frame`].
///
/// Validation stops at the first offending slot or request in input order. No
/// variant is a silent fallback: a rejected frame produces no plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrameError {
    /// `line_count + path_count` overflowed `usize`.
    SlotCountOverflow {
        /// Line request count.
        lines: usize,
        /// Path request count.
        paths: usize,
    },
    /// The metadata array does not have one element per request.
    SlotCountMismatch {
        /// Expected slot count, `lines + paths`.
        expected: usize,
        /// Actual metadata length.
        actual: usize,
    },
    /// A slot id is outside `0..slot_count`.
    SlotOutOfRange {
        /// Rejected slot id.
        slot: u32,
        /// Frame slot count.
        slot_count: usize,
    },
    /// Two metadata elements share one slot.
    DuplicateSlot {
        /// Repeated slot id.
        slot: u32,
    },
    /// A slot in the dense range has no metadata element.
    MissingSlot {
        /// Missing slot id.
        slot: u32,
    },
    /// A line request index is outside the line request slice.
    LineIndexOutOfRange {
        /// Rejected line index.
        index: u32,
        /// Line request count.
        line_count: usize,
    },
    /// A path request index is outside the path request slice.
    PathIndexOutOfRange {
        /// Rejected path index.
        index: u32,
        /// Path request count.
        path_count: usize,
    },
    /// Two slots draw the same line request.
    DuplicateLineTarget {
        /// Repeated line request index.
        index: u32,
    },
    /// Two slots draw the same path request.
    DuplicatePathTarget {
        /// Repeated path request index.
        index: u32,
    },
    /// A line request is not referenced by any slot.
    MissingLineTarget {
        /// Unreferenced line request index.
        index: u32,
    },
    /// A path request is not referenced by any slot.
    MissingPathTarget {
        /// Unreferenced path request index.
        index: u32,
    },
    /// Draw order validation failed.
    Order(OrderError),
    /// Clip resolution failed.
    Clip(ClipError),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SlotCountOverflow { lines, paths } => {
                write!(
                    f,
                    "frame has {lines} lines and {paths} paths, count overflow"
                )
            }
            Self::SlotCountMismatch { expected, actual } => {
                write!(f, "frame expects {expected} slots, metadata has {actual}")
            }
            Self::SlotOutOfRange { slot, slot_count } => {
                write!(f, "frame slot {slot} is outside {slot_count} slots")
            }
            Self::DuplicateSlot { slot } => write!(f, "frame has duplicate slot {slot}"),
            Self::MissingSlot { slot } => write!(f, "frame slot {slot} has no metadata"),
            Self::LineIndexOutOfRange { index, line_count } => {
                write!(f, "frame line index {index} is outside {line_count} lines")
            }
            Self::PathIndexOutOfRange { index, path_count } => {
                write!(f, "frame path index {index} is outside {path_count} paths")
            }
            Self::DuplicateLineTarget { index } => {
                write!(f, "frame draws line {index} more than once")
            }
            Self::DuplicatePathTarget { index } => {
                write!(f, "frame draws path {index} more than once")
            }
            Self::MissingLineTarget { index } => write!(f, "frame does not draw line {index}"),
            Self::MissingPathTarget { index } => write!(f, "frame does not draw path {index}"),
            Self::Order(error) => write!(f, "frame draw order: {error}"),
            Self::Clip(error) => write!(f, "frame clip: {error}"),
        }
    }
}

impl std::error::Error for FrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Order(error) => Some(error),
            Self::Clip(error) => Some(error),
            _ => None,
        }
    }
}

impl From<OrderError> for FrameError {
    fn from(error: OrderError) -> Self {
        Self::Order(error)
    }
}

impl From<ClipError> for FrameError {
    fn from(error: ClipError) -> Self {
        Self::Clip(error)
    }
}
