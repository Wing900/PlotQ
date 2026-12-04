//! Unified per-slot frame metadata for ordered, clipped drawing (C04).
//!
//! One frame is described by one [`FrameSlot`] array. Each element names the
//! drawable's frame slot, the request it draws, its ordering keys and its
//! optional clip rectangle. [`plan_frame`] validates that array once, sorts it
//! with [`crate::draw::order`] and resolves clips with [`crate::draw::clip`].
//!
//! Slots are unique and dense: `slot` is a permutation of `0..slot_count`, where
//! `slot_count = line_count + path_count`. The dense rule lets the prepared
//! frame address slots as a flat table without a second identity map. Every
//! request is referenced exactly once through [`FrameTarget`]; slots are never
//! inferred from filtered request arrays.
//!
//! Ordering follows Matplotlib's stable `Artist.zorder` sort: ascending finite
//! `zorder`, then ascending `insertion_index`, then ascending slot for repeated
//! insertion indices. Primitive kind never changes the order; the default
//! zorder belongs to the future Matplotlib API adapter.
//!
//! Clip rules come from [`crate::draw::clip`] alone. `None` restores the
//! full-target scissor, `Some(rect)` resolves to one integer scissor or
//! [`crate::draw::clip::ClipOutcome::Empty`], and an empty slot is skipped
//! without changing the scissor state. One slot covers every sub-pass of one
//! Artist, so segment, join, cap, dash and curve passes cannot disagree.
//!
//! The module is pure: no GPU state, no pass, no point iteration. Validation
//! finishes before the renderer touches resident resources or the frame
//! generation.
//!
//! Costs: one `FrameSlot` table (dense, one element per drawable), one sort key
//! per slot, one ordered slot list and one resolved clip outcome per slot.
//! Sorting is O(n log n) in drawables; nothing scales with point count.

mod error;
mod plan;
mod slot;

pub use error::FrameError;
pub use plan::{FramePlan, plan_frame};
pub use slot::{FrameSlot, FrameTarget};
