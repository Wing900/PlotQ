//! Unified draw order for mixed primitive kinds.
//!
//! Matplotlib draws one Axes' children in ascending `Artist.zorder` and keeps
//! ties in child-list order: `_AxesBase.draw` takes `self.get_children()` and
//! applies the stable `sorted(artists, key=attrgetter('zorder'))`
//! (`lib/matplotlib/axes/_base.py:3325` and `:3346`, commit
//! `d3ca9172e392048ec242b90e8423e88d1a3000b2`). This module reproduces that
//! rule over caller-assigned frame slots so Line2D, Path2D and later kinds
//! interleave in one sequence instead of being drawn per type.
//!
//! The module is a pure ordering layer. It owns no GPU state, reads no point
//! data and never owns a render pass. The caller prepares resources and encodes
//! compute work first, then walks [`OrderPlan::slots`] to encode draws.
//!
//! Ordering rule:
//! 1. Ascending `zorder`; every value must be finite, negatives are allowed.
//! 2. Equal `zorder`: ascending `insertion_index`.
//! 3. Equal `zorder` and `insertion_index`: ascending `slot`.
//!
//! Rule 3 makes the result a total order even when a caller reuses insertion
//! indices, so the frame never depends on sort stability. With unique
//! insertion indices, rule 3 never runs and the order matches Matplotlib's
//! stable tie behaviour; callers that number slots in child-list order match it
//! even when insertion indices repeat.
//!
//! A single Artist occupies exactly one slot. Its segment, join, cap and dash
//! sub-passes stay inside that slot and are never sorted separately. Sorting
//! never groups entries by primitive type and never builds a per-primitive
//! render pass.
//!
//! Depth ordering for mplot3d compatibility is out of scope here; C09 owns it.
//!
//! Costs: one validation pass over the entries, one `sort_unstable_by`, O(n log
//! n) comparisons and O(n) memory for sort keys plus the returned slot list.
//! `n` is the number of drawables, never the number of points.

mod entry;
mod error;
mod plan;

pub use entry::OrderEntry;
pub use error::OrderError;
pub use plan::{OrderPlan, plan_order};
