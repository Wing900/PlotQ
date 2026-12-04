//! Frame clip plan aligned with the ordered draw slot list.
use super::{ClipError, ClipOutcome, ClipRect, ClipTarget, ScissorAction};

/// Clip input for one frame slot.
///
/// `slot` is the caller's frame slot id, the same id the draw-order plan
/// orders. It identifies the slot position, never an Artist, a LineId or a
/// PathId, so the clip layer cannot become a second identity system.
/// `rect: None` means the Artist requested no clip; `Some(rect)` is the solved
/// physical-pixel bounding rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRequest {
    /// Slot id assigned by the caller.
    pub slot: u32,
    /// Clip rectangle in display pixels, or `None` for no clip.
    pub rect: Option<ClipRect>,
}

/// Resolved clip state for one ordered slot list.
///
/// Entry `i` corresponds to `order_slots[i]`, exactly the sequence an encoder
/// walks. Resolution validates the alignment, so a lookup cannot silently
/// return another slot's clip. The plan stores the target it was solved for;
/// applying it to a different size is a typed error instead of a stale scissor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipPlan {
    target: ClipTarget,
    slots: Vec<u32>,
    outcomes: Vec<ClipOutcome>,
}

impl ClipPlan {
    pub(super) fn from_parts(
        target: ClipTarget,
        slots: Vec<u32>,
        outcomes: Vec<ClipOutcome>,
    ) -> Self {
        debug_assert_eq!(slots.len(), outcomes.len(), "clip plan must be dense");
        Self {
            target,
            slots,
            outcomes,
        }
    }

    /// Physical target size the plan was resolved for.
    pub fn target(&self) -> ClipTarget {
        self.target
    }

    /// Number of ordered slots.
    pub fn len(&self) -> usize {
        self.outcomes.len()
    }

    /// Whether the frame has no slot.
    pub fn is_empty(&self) -> bool {
        self.outcomes.is_empty()
    }

    /// Slot id at one draw position.
    pub fn slot(&self, index: usize) -> Option<u32> {
        self.slots.get(index).copied()
    }

    /// Clip outcome at one draw position.
    pub fn outcome(&self, index: usize) -> Option<ClipOutcome> {
        self.outcomes.get(index).copied()
    }

    /// All outcomes in draw order, for diagnostics and tests.
    pub fn outcomes(&self) -> &[ClipOutcome] {
        &self.outcomes
    }

    /// Pass action for one draw position.
    ///
    /// `index` is the position in the ordered slot list. This form fits a
    /// caller that keeps one structure owning both the ordered slot list and
    /// this plan, such as `draw::frame::FramePlan`; the pairing is then
    /// structural and cannot drift.
    ///
    /// # Errors
    ///
    /// Returns [`ClipError::TargetMismatch`] when `target` differs from the
    /// resolved size (a resize or DPI change that was not re-solved) and
    /// [`ClipError::UnknownSlotIndex`] when `index` is outside the plan.
    pub fn action(&self, index: usize, target: ClipTarget) -> Result<ScissorAction, ClipError> {
        if target != self.target {
            return Err(ClipError::TargetMismatch {
                resolved: self.target,
                requested: target,
            });
        }
        let outcome = *self
            .outcomes
            .get(index)
            .ok_or(ClipError::UnknownSlotIndex {
                index,
                len: self.outcomes.len(),
            })?;
        Ok(outcome.action(target))
    }

    /// Pass action checked against the slot the encoder is about to draw.
    ///
    /// `slot` comes from the caller's current order plan. Use this form when
    /// the ordered slot list and the plan travel separately: the check makes a
    /// plan built for an older order fail instead of returning another
    /// Artist's clip at the same position.
    ///
    /// # Errors
    ///
    /// Returns [`ClipError::TargetMismatch`] for a size change,
    /// [`ClipError::UnknownSlotIndex`] when `index` is outside the plan, and
    /// [`ClipError::StaleSlot`] when this plan holds a different slot at
    /// `index`.
    pub fn action_for_slot(
        &self,
        index: usize,
        slot: u32,
        target: ClipTarget,
    ) -> Result<ScissorAction, ClipError> {
        if target != self.target {
            return Err(ClipError::TargetMismatch {
                resolved: self.target,
                requested: target,
            });
        }
        let planned = *self.slots.get(index).ok_or(ClipError::UnknownSlotIndex {
            index,
            len: self.slots.len(),
        })?;
        if planned != slot {
            return Err(ClipError::StaleSlot {
                index,
                planned,
                current: slot,
            });
        }
        Ok(self.outcomes[index].action(target))
    }
}
