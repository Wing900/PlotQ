//! Rectangle intersection, Agg-parity rounding and plan construction.
use std::collections::HashSet;

use super::{ClipError, ClipOutcome, ClipPlan, ClipRect, ClipRequest, ClipTarget, ScissorRect};

/// Resolve every ordered slot's clip rectangle for one physical target.
///
/// `order_slots` is the ordered draw list, exactly `OrderPlan::slots()`.
/// `requests[i]` must carry `order_slots[i]`; the alignment check makes it
/// impossible to attach a clip to the wrong drawable. Resolution is pure: no
/// GPU work, no allocation per point, no pass state.
///
/// # Errors
///
/// Returns [`ClipError::DuplicateSlot`] for a repeated ordered slot,
/// [`ClipError::SlotCountMismatch`] for different list lengths and
/// [`ClipError::SlotMismatch`] for a misplaced request. Non-finite rectangles
/// are already rejected by [`ClipRect::from_display_pixels`].
pub fn resolve_clip(
    target: ClipTarget,
    order_slots: &[u32],
    requests: &[ClipRequest],
) -> Result<ClipPlan, ClipError> {
    let mut seen = HashSet::with_capacity(order_slots.len());
    for slot in order_slots {
        if !seen.insert(*slot) {
            return Err(ClipError::DuplicateSlot { slot: *slot });
        }
    }
    if order_slots.len() != requests.len() {
        return Err(ClipError::SlotCountMismatch {
            ordered: order_slots.len(),
            requests: requests.len(),
        });
    }
    let mut outcomes = Vec::with_capacity(requests.len());
    for (index, (slot, request)) in order_slots.iter().zip(requests).enumerate() {
        if request.slot != *slot {
            return Err(ClipError::SlotMismatch {
                index,
                expected: *slot,
                actual: request.slot,
            });
        }
        outcomes.push(resolve_slot(target, request.rect));
    }
    Ok(ClipPlan::from_parts(target, order_slots.to_vec(), outcomes))
}

fn resolve_slot(target: ClipTarget, rect: Option<ClipRect>) -> ClipOutcome {
    match rect {
        None => ClipOutcome::Unclipped,
        Some(rect) => resolve_rect(target, rect),
    }
}

fn resolve_rect(target: ClipTarget, rect: ClipRect) -> ClipOutcome {
    let width = f64::from(target.width());
    let height = f64::from(target.height());

    // Intersect with the canvas in continuous display space, then flip y.
    let left = rect.min_x().clamp(0.0, width);
    let right = rect.max_x().clamp(0.0, width);
    let top = (height - rect.max_y()).clamp(0.0, height);
    let bottom = (height - rect.min_y()).clamp(0.0, height);

    let left = round_edge(left);
    let right = round_edge(right);
    let top = round_edge(top);
    let bottom = round_edge(bottom);

    if right <= left || bottom <= top {
        return ClipOutcome::Empty;
    }
    ClipOutcome::Scissor(ScissorRect::from_bounds(
        left as u32,
        top as u32,
        right as u32,
        bottom as u32,
    ))
}

/// Agg's edge rounding: `floor(v + 0.5)`, halves toward `+inf`.
///
/// `f64::round` is half-away-from-zero and is not used. Canvas-clamped inputs
/// keep both formulas equal, and matching Agg verbatim also covers off-canvas
/// values before clamping.
fn round_edge(value: f64) -> f64 {
    (value + 0.5).floor()
}
