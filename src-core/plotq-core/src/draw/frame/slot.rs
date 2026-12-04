//! Per-slot frame metadata types.
use crate::draw::clip::ClipRect;

/// Which request one frame slot draws.
///
/// The index is explicit in the caller's request slice. It is never inferred
/// from the position of a filtered array.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameTarget {
    /// Index into the frame's line request slice.
    Line(u32),
    /// Index into the frame's curve/path request slice.
    Path(u32),
}

/// Metadata for one drawable in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameSlot {
    /// Frame slot id; unique and dense in `0..slot_count`.
    pub slot: u32,
    /// Request drawn by this slot.
    pub target: FrameTarget,
    /// Finite draw priority; lower values draw first.
    pub zorder: f64,
    /// Child-list position; lower values draw first on equal `zorder`.
    pub insertion_index: u64,
    /// Solved physical-pixel clip rectangle, or `None` for no clip.
    pub clip: Option<ClipRect>,
}
