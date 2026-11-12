//! Typed clip failures.
use std::fmt;

use super::ClipTarget;

/// One edge of a [`super::ClipRect`], used to locate a rejected value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipEdge {
    /// `min_x`, the left edge in display space.
    MinX,
    /// `min_y`, the bottom edge in display space.
    MinY,
    /// `max_x`, the right edge in display space.
    MaxX,
    /// `max_y`, the top edge in display space.
    MaxY,
}

impl ClipEdge {
    /// Stable lower-case name used in diagnostics and test assertions.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MinX => "min_x",
            Self::MinY => "min_y",
            Self::MaxX => "max_x",
            Self::MaxY => "max_y",
        }
    }
}

impl fmt::Display for ClipEdge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Typed failures from clip construction and plan application.
///
/// Every variant is a rejected input or a stale plan, never a silent fallback.
/// Callers must not draw an unresolved slot: an error means the clip state for
/// that frame is unknown, and guessing it would leak the previous scissor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ClipError {
    /// A clip edge is NaN or infinite.
    NonFiniteEdge {
        /// Rejected edge.
        edge: ClipEdge,
        /// Rejected value.
        value: f64,
    },
    /// The physical target size has a zero dimension.
    InvalidTarget {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
    },
    /// The ordered slot list repeats a slot.
    DuplicateSlot {
        /// Slot value seen more than once.
        slot: u32,
    },
    /// The request list and the ordered slot list have different lengths.
    SlotCountMismatch {
        /// Number of ordered slots.
        ordered: usize,
        /// Number of clip requests.
        requests: usize,
    },
    /// A request is attached to a different slot than the ordered list at that
    /// position.
    SlotMismatch {
        /// Position in the ordered slot list.
        index: usize,
        /// Slot id from the ordered list.
        expected: u32,
        /// Slot id carried by the request.
        actual: u32,
    },
    /// A draw index has no resolved outcome.
    UnknownSlotIndex {
        /// Requested position in the ordered slot list.
        index: usize,
        /// Number of resolved slots.
        len: usize,
    },
    /// The plan holds another slot at this draw position than the caller's
    /// current ordered list, so the plan predates a reorder and must be
    /// rebuilt. A same-size frame with a new order hits this; only a generation
    /// check can detect new clip data for an unchanged order.
    StaleSlot {
        /// Position in the ordered slot list.
        index: usize,
        /// Slot stored in the plan.
        planned: u32,
        /// Slot the caller is about to encode.
        current: u32,
    },
    /// The plan was resolved for a different physical target size.
    TargetMismatch {
        /// Target stored in the plan.
        resolved: ClipTarget,
        /// Target passed to the action lookup.
        requested: ClipTarget,
    },
    /// A scissor rectangle is not encodable.
    InvalidScissor {
        /// Left edge in pixel indices.
        x: u32,
        /// Top edge in pixel indices.
        y: u32,
        /// Width in pixels; must be positive.
        width: u32,
        /// Height in pixels; must be positive.
        height: u32,
    },
}

impl fmt::Display for ClipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteEdge { edge, value } => {
                write!(f, "clip rectangle {edge} edge is not finite: {value}")
            }
            Self::InvalidTarget { width, height } => {
                write!(f, "clip target {width}x{height} must be positive")
            }
            Self::DuplicateSlot { slot } => {
                write!(f, "clip order has duplicate slot {slot}")
            }
            Self::SlotCountMismatch { ordered, requests } => write!(
                f,
                "clip order has {ordered} slots but {requests} clip requests"
            ),
            Self::SlotMismatch {
                index,
                expected,
                actual,
            } => write!(
                f,
                "clip request {index} is for slot {actual}, ordered slot is {expected}"
            ),
            Self::UnknownSlotIndex { index, len } => {
                write!(f, "clip draw index {index} is outside {len} resolved slots")
            }
            Self::StaleSlot {
                index,
                planned,
                current,
            } => write!(
                f,
                "clip plan slot {planned} at draw index {index} used as slot {current}; rebuild the plan"
            ),
            Self::TargetMismatch {
                resolved,
                requested,
            } => write!(
                f,
                "clip plan resolved for {}x{} applied to {}x{}",
                resolved.width(),
                resolved.height(),
                requested.width(),
                requested.height()
            ),
            Self::InvalidScissor {
                x,
                y,
                width,
                height,
            } => write!(
                f,
                "scissor x={x} y={y} width={width} height={height} is not encodable"
            ),
        }
    }
}

impl std::error::Error for ClipError {}
