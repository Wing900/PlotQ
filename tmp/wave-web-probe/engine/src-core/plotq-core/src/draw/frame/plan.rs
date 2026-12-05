//! Frame metadata validation, ordering and clip resolution.
use crate::draw::clip::{
    ClipError, ClipOutcome, ClipPlan, ClipRequest, ClipTarget, ScissorAction, resolve_clip,
};
use crate::draw::order::{OrderEntry, plan_order};

use super::{FrameError, FrameSlot, FrameTarget};

/// Validated frame metadata: ordered slots, explicit request targets and one
/// resolved clip outcome per draw position.
///
/// The plan stores slots densely (`slots[slot].slot == slot`), the sorted slot
/// list, and the request-to-slot mapping for both request slices. It owns no
/// GPU state and is independent of the renderer's resident resources.
#[derive(Debug, Clone, PartialEq)]
pub struct FramePlan {
    order: crate::draw::order::OrderPlan,
    clips: ClipPlan,
    slots: Vec<FrameSlot>,
    line_slots: Vec<Option<u32>>,
    path_slots: Vec<Option<u32>>,
}

/// Validate one frame's metadata and resolve its draw order and clips.
///
/// The input is read only. All checks, the sort and clip resolution complete
/// before the function returns, so a caller can reject a frame before changing
/// resident resources or the frame generation.
///
/// # Errors
///
/// Returns [`FrameError::SlotCountOverflow`] or
/// [`FrameError::SlotCountMismatch`] for a wrong slot count,
/// [`FrameError::SlotOutOfRange`] or [`FrameError::DuplicateSlot`] for bad slot
/// ids, the `LineIndex`/`PathIndex` and duplicate/missing target variants for an
/// inexplicit request mapping, and [`FrameError::Order`] or
/// [`FrameError::Clip`] when the delegated order or clip plans reject the frame.
pub fn plan_frame(
    target: ClipTarget,
    line_count: usize,
    path_count: usize,
    slots: &[FrameSlot],
) -> Result<FramePlan, FrameError> {
    let slot_count = line_count
        .checked_add(path_count)
        .ok_or(FrameError::SlotCountOverflow {
            lines: line_count,
            paths: path_count,
        })?;
    if slots.len() != slot_count {
        return Err(FrameError::SlotCountMismatch {
            expected: slot_count,
            actual: slots.len(),
        });
    }

    let mut dense: Vec<Option<FrameSlot>> = vec![None; slot_count];
    let mut line_slots: Vec<Option<u32>> = vec![None; line_count];
    let mut path_slots: Vec<Option<u32>> = vec![None; path_count];
    for entry in slots {
        let slot = entry.slot as usize;
        if slot >= slot_count {
            return Err(FrameError::SlotOutOfRange {
                slot: entry.slot,
                slot_count,
            });
        }
        if dense[slot].is_some() {
            return Err(FrameError::DuplicateSlot { slot: entry.slot });
        }
        match entry.target {
            FrameTarget::Line(index) => {
                let line = index as usize;
                if line >= line_count {
                    return Err(FrameError::LineIndexOutOfRange { index, line_count });
                }
                if line_slots[line].is_some() {
                    return Err(FrameError::DuplicateLineTarget { index });
                }
                line_slots[line] = Some(entry.slot);
            }
            FrameTarget::Path(index) => {
                let path = index as usize;
                if path >= path_count {
                    return Err(FrameError::PathIndexOutOfRange { index, path_count });
                }
                if path_slots[path].is_some() {
                    return Err(FrameError::DuplicatePathTarget { index });
                }
                path_slots[path] = Some(entry.slot);
            }
        }
        dense[slot] = Some(*entry);
    }

    let mut slots = Vec::with_capacity(slot_count);
    for (slot, entry) in dense.into_iter().enumerate() {
        slots.push(entry.ok_or(FrameError::MissingSlot { slot: slot as u32 })?);
    }
    if let Some(index) = line_slots.iter().position(Option::is_none) {
        return Err(FrameError::MissingLineTarget {
            index: index as u32,
        });
    }
    if let Some(index) = path_slots.iter().position(Option::is_none) {
        return Err(FrameError::MissingPathTarget {
            index: index as u32,
        });
    }

    let mut order_entries = Vec::with_capacity(slot_count);
    for entry in &slots {
        order_entries.push(OrderEntry {
            slot: entry.slot,
            zorder: entry.zorder,
            insertion_index: entry.insertion_index,
        });
    }
    let order = plan_order(&order_entries).map_err(FrameError::Order)?;

    let mut clip_requests = Vec::with_capacity(order.len());
    for slot in order.slots() {
        let entry = slots
            .get(*slot as usize)
            .ok_or(FrameError::MissingSlot { slot: *slot })?;
        clip_requests.push(ClipRequest {
            slot: *slot,
            rect: entry.clip,
        });
    }
    let clips = resolve_clip(target, order.slots(), &clip_requests).map_err(FrameError::Clip)?;

    Ok(FramePlan {
        order,
        clips,
        slots,
        line_slots,
        path_slots,
    })
}

impl FramePlan {
    /// Slot ids in draw order; the first entry draws first.
    pub fn ordered_slots(&self) -> &[u32] {
        self.order.slots()
    }

    /// Number of ordered slots.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether the frame has no drawable.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// Metadata for one slot id.
    pub fn slot(&self, slot: u32) -> Option<&FrameSlot> {
        self.slots.get(slot as usize)
    }

    /// Request drawn by one slot id.
    pub fn target(&self, slot: u32) -> Option<FrameTarget> {
        self.slot(slot).map(|entry| entry.target)
    }

    /// Slot assigned to one line request index.
    pub fn line_slot(&self, index: usize) -> Option<u32> {
        self.line_slots.get(index).copied().flatten()
    }

    /// Slot assigned to one path request index.
    pub fn path_slot(&self, index: usize) -> Option<u32> {
        self.path_slots.get(index).copied().flatten()
    }

    /// Slot id at one position in [`Self::ordered_slots`].
    pub fn slot_at(&self, draw_index: usize) -> Option<u32> {
        self.order.slots().get(draw_index).copied()
    }

    /// Resolved clip plan for this frame.
    pub fn clips(&self) -> &ClipPlan {
        &self.clips
    }

    /// Clip outcome resolved for one position in [`Self::ordered_slots`].
    ///
    /// Returns `None` for a position outside the plan.
    pub fn clip_outcome(&self, draw_index: usize) -> Option<ClipOutcome> {
        self.clips.outcome(draw_index)
    }

    /// Target size the clip plan was resolved for.
    pub fn clip_target(&self) -> ClipTarget {
        self.clips.target()
    }

    /// Pass action for one draw position in [`Self::ordered_slots`].
    ///
    /// # Errors
    ///
    /// Returns [`ClipError::UnknownSlotIndex`] for a position outside the plan.
    /// The plan's own target size is used, so a [`ClipError::TargetMismatch`]
    /// here would indicate a corrupted plan.
    ///
    /// [`ClipError::TargetMismatch`]: crate::draw::clip::ClipError::TargetMismatch
    pub fn clip_action(&self, draw_index: usize) -> Result<ScissorAction, ClipError> {
        self.clips.action(draw_index, self.clips.target())
    }
}
