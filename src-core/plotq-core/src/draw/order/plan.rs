//! Ordering key validation and stable frame order construction.
use std::collections::HashSet;

use super::{OrderEntry, OrderError};

/// Deterministic draw order for one frame.
///
/// The plan holds caller slot ids in draw order and owns no drawable state. It
/// is a snapshot: later changes to the input entries do not affect it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderPlan {
    slots: Vec<u32>,
}

impl OrderPlan {
    /// Slot ids in draw order; the first entry draws first.
    pub fn slots(&self) -> &[u32] {
        &self.slots
    }

    /// Number of ordered slots.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether the frame has no drawable to order.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

#[derive(Clone, Copy)]
struct SortKey {
    slot: u32,
    insertion_index: u64,
    zorder: f64,
}

/// Compare two validated zorders.
///
/// Both values are finite, so `-0.0` and `0.0` stay equal and fall through to
/// the insertion index, matching Matplotlib's float comparison.
fn compare_zorder(left: f64, right: f64) -> std::cmp::Ordering {
    if left < right {
        std::cmp::Ordering::Less
    } else if left > right {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// Validate the frame entries and return their draw order.
///
/// The input is read only. Empty input yields an empty plan. Lower `zorder`
/// draws first; equal `zorder` keeps ascending `insertion_index`; equal
/// `insertion_index` falls back to ascending `slot`, so the result is a total
/// order independent of sort stability.
///
/// # Errors
///
/// Returns [`OrderError::NonFiniteZOrder`] for NaN or infinite `zorder`,
/// [`OrderError::DuplicateSlot`] for a repeated slot and
/// [`OrderError::EntryCountExceeded`] when the frame exceeds the `u32` slot
/// space.
pub fn plan_order(entries: &[OrderEntry]) -> Result<OrderPlan, OrderError> {
    if entries.len() > u32::MAX as usize {
        return Err(OrderError::EntryCountExceeded {
            count: entries.len(),
            limit: u32::MAX as usize,
        });
    }
    let mut keys = Vec::with_capacity(entries.len());
    let mut seen = HashSet::with_capacity(entries.len());
    for entry in entries {
        if !entry.zorder.is_finite() {
            return Err(OrderError::NonFiniteZOrder {
                slot: entry.slot,
                zorder: entry.zorder,
            });
        }
        if !seen.insert(entry.slot) {
            return Err(OrderError::DuplicateSlot { slot: entry.slot });
        }
        keys.push(SortKey {
            slot: entry.slot,
            insertion_index: entry.insertion_index,
            zorder: entry.zorder,
        });
    }
    keys.sort_unstable_by(|left, right| {
        compare_zorder(left.zorder, right.zorder)
            .then_with(|| left.insertion_index.cmp(&right.insertion_index))
            .then_with(|| left.slot.cmp(&right.slot))
    });
    Ok(OrderPlan {
        slots: keys.into_iter().map(|key| key.slot).collect(),
    })
}
