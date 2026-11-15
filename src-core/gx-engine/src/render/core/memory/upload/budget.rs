//! Staging pool budget policy.
//!
//! The pool is bounded by slot records and by total capacity. Both budgets
//! count slots that are waiting for a submission, slots the CPU may reuse, and
//! slots that were lost to a dropped or failed submission. When no slot can be
//! released the caller falls back to native writes instead of waiting.

use super::{MAX_SLOTS, MAX_TOTAL_BYTES};

/// Lifecycle of one staging slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotState {
    /// The CPU may write; the submission that last read it completed.
    Free,
    /// Handed to a submission and waiting for its completion callback.
    Submitted,
    /// A submission was dropped before running, or its remap failed. The slot
    /// is retained for accounting and eviction but must not be reused.
    Lost,
}

/// Device-free view of a slot for the pool policy.
#[derive(Debug, Clone, Copy)]
pub(super) struct SlotMeta {
    pub(super) id: u64,
    pub(super) capacity: u64,
    pub(super) state: SlotState,
}

/// What the pool must do before it can create a slot of a given capacity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Ready,
    Evict(usize),
    Full,
}

/// Pick the slot to release so `needed` more capacity fits both budgets.
///
/// `Lost` is preferred over `Free`: a lost slot is only usable again if its
/// completion callback arrives, while a free slot is immediately reusable by a
/// later small frame. `Submitted` is never evicted. When every slot is
/// submitted the pool reports `Full` and the caller falls back to native
/// writes.
pub(super) fn make_room(metas: &[SlotMeta], needed: u64) -> Room {
    let total: u64 = metas.iter().map(|meta| meta.capacity).sum();
    if metas.len() < MAX_SLOTS && total.saturating_add(needed) <= MAX_TOTAL_BYTES {
        return Room::Ready;
    }
    let oldest = |state: SlotState| {
        metas
            .iter()
            .enumerate()
            .filter(|(_, meta)| meta.state == state)
            .min_by_key(|(_, meta)| meta.id)
            .map(|(index, _)| index)
    };
    if let Some(index) = oldest(SlotState::Lost) {
        return Room::Evict(index);
    }
    if let Some(index) = oldest(SlotState::Free) {
        return Room::Evict(index);
    }
    Room::Full
}

#[cfg(test)]
mod tests;
