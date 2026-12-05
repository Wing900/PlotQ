//! Ordering inputs supplied by the frame caller.

/// Ordering inputs for one drawable in one frame.
///
/// The caller assigns one entry per drawable (Line2D, Path2D, later kinds) and
/// keeps the slot-to-drawable mapping. The sort reads only these three fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderEntry {
    /// Caller-assigned frame index. Unique within one frame; values need not be
    /// dense and carry no ordering meaning beyond the final tie-break.
    pub slot: u32,
    /// Draw priority; lower values draw first. Must be finite, negatives are
    /// allowed.
    pub zorder: f64,
    /// Creation or child-list position; lower values draw first on equal
    /// `zorder`. Duplicates are accepted and resolved by ascending `slot`.
    ///
    /// Assigning this field in the caller's child-list order matches
    /// Matplotlib's insertion-order tie-break for `Artist.zorder` ties.
    pub insertion_index: u64,
}
