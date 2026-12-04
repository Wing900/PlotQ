//! Cached logical batch layout: the part of a frame plan that only changes
//! when the frame's structure changes.
//!
//! # What is cached
//!
//! [`FramePlan`] validates slot metadata, sorts the painter order and resolves
//! one clip outcome per draw position. All three are pure functions of the
//! target size and the slot list, so a dense frame that replaces every
//! endpoint but keeps its slots pays for them once.
//!
//! [`BatchLayout`] holds that plan plus the draw-list shell: the slot ids in
//! painter order and the request-to-slot maps. Those are structural too. The
//! per-frame values a plan needs (frame id, stats, uploads, descriptors) stay
//! on [`crate::render::primitives::stroke::LineFramePlan`] and are rebuilt every frame.
//!
//! # Ownership
//!
//! The plan is behind an `Arc` that the layout and every frame plan share. A
//! frame borrows the cached plan by cloning the handle, so the layout keeps a
//! complete plan at all times and a frame plan that outlives its prepare call
//! cannot leave the cache empty. The per-frame identity (renderer instance,
//! frame id, target, stats) lives on the frame plan and is never shared.
//!
//! # What is not cached
//!
//! Data revisions, uniform keys, lease validity and arena generations change
//! every frame and are never part of the key. A cached layout that passes its
//! key check is still revalidated per line by the geometry pass.
//!
//! # Key
//!
//! [`PlanKey`] is a hash of the ordered slot list plus the target size and the
//! alpha mode. A steady-state frame compares one small value instead of
//! sorting slots and resolving clips again. A caller that reorders slots,
//! changes a zorder, changes a clip or changes the target size produces a
//! different key and forces a rebuild.
//!
//! A hash alone cannot prove structural equality: two different slot lists can
//! collide. The key is therefore a fast rejection only, and [`BatchLayout::matches`]
//! confirms a hit by comparing the retained slot list itself.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::draw::clip::ClipTarget;
use crate::draw::frame::{FramePlan, FrameSlot, FrameTarget, plan_frame};

use super::super::frame::FrameAlphaMode;
use super::super::{LineError, LineTargetInfo};

/// Structural identity of one frame's layout.
///
/// Two frames with equal keys are candidates for the same [`FramePlan`]. The
/// key is a hash, so equality is a necessary condition only; the retained
/// slot list confirms it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlanKey {
    hash: u64,
    slot_count: u32,
    width: u32,
    height: u32,
    alpha: FrameAlphaMode,
}

impl PlanKey {
    /// Compute the key of one frame's structural inputs.
    pub(crate) fn new(target: LineTargetInfo, alpha: FrameAlphaMode, slots: &[FrameSlot]) -> Self {
        let mut hasher = DefaultHasher::new();
        slots.len().hash(&mut hasher);
        for slot in slots {
            slot.slot.hash(&mut hasher);
            match slot.target {
                FrameTarget::Line(index) => {
                    0_u8.hash(&mut hasher);
                    index.hash(&mut hasher);
                }
                FrameTarget::Path(index) => {
                    1_u8.hash(&mut hasher);
                    index.hash(&mut hasher);
                }
            }
            slot.zorder.to_bits().hash(&mut hasher);
            slot.insertion_index.hash(&mut hasher);
            match slot.clip {
                None => 0_u8.hash(&mut hasher),
                Some(rect) => {
                    1_u8.hash(&mut hasher);
                    rect.min_x().to_bits().hash(&mut hasher);
                    rect.min_y().to_bits().hash(&mut hasher);
                    rect.max_x().to_bits().hash(&mut hasher);
                    rect.max_y().to_bits().hash(&mut hasher);
                }
            }
        }
        Self {
            hash: hasher.finish(),
            slot_count: u32::try_from(slots.len()).unwrap_or(u32::MAX),
            width: target.width,
            height: target.height,
            alpha,
        }
    }
}

/// Compare two slot lists for structural equality.
///
/// `FrameSlot` is `PartialEq` but not `Eq` (it carries an `f64` zorder), so the
/// comparison is written out: every field is compared bitwise for the float,
/// which treats `-0.0` and `0.0` as different layouts. They produce different
/// keys too, so the two checks agree.
fn slots_equal(left: &[FrameSlot], right: &[FrameSlot]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(left, right)| {
            left.slot == right.slot
                && left.target == right.target
                && left.zorder.to_bits() == right.zorder.to_bits()
                && left.insertion_index == right.insertion_index
                && match (left.clip, right.clip) {
                    (None, None) => true,
                    (Some(left), Some(right)) => {
                        left.min_x().to_bits() == right.min_x().to_bits()
                            && left.min_y().to_bits() == right.min_y().to_bits()
                            && left.max_x().to_bits() == right.max_x().to_bits()
                            && left.max_y().to_bits() == right.max_y().to_bits()
                    }
                    _ => false,
                }
        })
}

/// Validate one frame's structural inputs into a fresh plan.
fn build_frame(
    target: LineTargetInfo,
    line_count: usize,
    path_count: usize,
    slots: &[FrameSlot],
) -> Result<FramePlan, LineError> {
    let clip_target = ClipTarget::new(target.width, target.height)
        .map_err(crate::draw::frame::FrameError::Clip)?;
    Ok(plan_frame(clip_target, line_count, path_count, slots)?)
}

/// The cached part of one frame: validated plan plus draw-list shell.
///
/// Owned by the renderer. A frame that changes structure replaces the whole
/// layout; a frame that does not shares the plan through an `Arc` and pays
/// nothing for validation, ordering or clip resolution.
#[derive(Debug)]
pub(crate) struct BatchLayout {
    key: PlanKey,
    /// Retained slot list, so a key hit is confirmed by structure.
    slots: Vec<FrameSlot>,
    /// Validated plan, shared with every frame plan prepared from this layout.
    frame: Arc<FramePlan>,
    /// Slot ids in painter order.
    draw_order: Vec<u32>,
    /// Per line request index: the slot it draws into.
    line_slots: Vec<u32>,
    /// Per path request index: the slot it draws into.
    path_slots: Vec<u32>,
    /// Number of line requests this layout was built for.
    line_count: usize,
    /// Number of path requests this layout was built for.
    path_count: usize,
}

impl BatchLayout {
    /// Build a layout from scratch for one frame's structural inputs.
    ///
    /// # Errors
    ///
    /// Returns every error [`plan_frame`] reports.
    pub(crate) fn build(
        target: LineTargetInfo,
        alpha: FrameAlphaMode,
        line_count: usize,
        path_count: usize,
        slots: &[FrameSlot],
    ) -> Result<Self, LineError> {
        let frame = build_frame(target, line_count, path_count, slots)?;
        Ok(Self::assemble(
            target, alpha, line_count, path_count, slots, frame,
        ))
    }

    /// Assemble a layout around an already validated plan.
    fn assemble(
        target: LineTargetInfo,
        alpha: FrameAlphaMode,
        line_count: usize,
        path_count: usize,
        slots: &[FrameSlot],
        frame: FramePlan,
    ) -> Self {
        let mut layout = Self {
            key: PlanKey::new(target, alpha, slots),
            slots: slots.to_vec(),
            draw_order: Vec::new(),
            line_slots: Vec::new(),
            path_slots: Vec::new(),
            frame: Arc::new(frame),
            line_count,
            path_count,
        };
        layout.refill_maps();
        layout
    }

    /// Rebuild this layout for new structural inputs.
    ///
    /// The candidate is built completely before anything is replaced, so a
    /// rejected frame leaves the previous layout intact and still matching its
    /// own key. A rebuild at an unchanged slot count reuses the layout's
    /// vectors, so the replacement allocates only the plan itself.
    ///
    /// # Errors
    ///
    /// Same errors as [`Self::build`]. On failure this layout is unchanged.
    pub(crate) fn rebuild(
        &mut self,
        target: LineTargetInfo,
        alpha: FrameAlphaMode,
        line_count: usize,
        path_count: usize,
        slots: &[FrameSlot],
    ) -> Result<(), LineError> {
        let frame = build_frame(target, line_count, path_count, slots)?;
        let candidate = Self::assemble(target, alpha, line_count, path_count, slots, frame);
        *self = candidate;
        Ok(())
    }

    fn refill_maps(&mut self) {
        self.draw_order.clear();
        self.draw_order
            .extend_from_slice(self.frame.ordered_slots());
        self.line_slots.clear();
        for index in 0..self.line_count {
            if let Some(slot) = self.frame.line_slot(index) {
                self.line_slots.push(slot);
            }
        }
        self.path_slots.clear();
        for index in 0..self.path_count {
            if let Some(slot) = self.frame.path_slot(index) {
                self.path_slots.push(slot);
            }
        }
    }

    /// Whether this layout was built for the same structural inputs.
    ///
    /// The hash rejects a mismatch cheaply; a hash hit is then confirmed by
    /// comparing the retained slot list, so a collision can never reuse a plan
    /// built for a different frame.
    pub(crate) fn matches(
        &self,
        target: LineTargetInfo,
        alpha: FrameAlphaMode,
        line_count: usize,
        path_count: usize,
        slots: &[FrameSlot],
    ) -> bool {
        self.line_count == line_count
            && self.path_count == path_count
            && self.key == PlanKey::new(target, alpha, slots)
            && slots_equal(&self.slots, slots)
    }

    /// Validated plan for this layout.
    ///
    /// The handle is shared, so a frame plan prepared from this layout keeps
    /// the same plan alive after the layout is rebuilt.
    pub(crate) fn frame(&self) -> &Arc<FramePlan> {
        &self.frame
    }

    /// Slot ids in painter order.
    #[cfg(test)]
    pub(crate) fn draw_order(&self) -> &[u32] {
        &self.draw_order
    }

    /// Slot one line request index draws into.
    #[allow(dead_code)]
    pub(crate) fn line_slot(&self, index: usize) -> Option<u32> {
        self.line_slots.get(index).copied()
    }

    /// Slot one path request index draws into.
    #[allow(dead_code)]
    pub(crate) fn path_slot(&self, index: usize) -> Option<u32> {
        self.path_slots.get(index).copied()
    }
}
