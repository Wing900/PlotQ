//! Whole-snapshot validation followed by linear plan construction.
use std::collections::HashMap;

use super::types::{
    CompositionError as Error, FigureComposition, FigureNode, FramePlan, PhysicalRect, PlanBudget,
    PlanStep, ViewId, ViewKind,
};

fn valid_rect(rect: PhysicalRect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|v| v.is_finite())
        && rect.width >= 0.0
        && rect.height >= 0.0
        && (rect.x + rect.width).is_finite()
        && (rect.y + rect.height).is_finite()
}

fn scissor(rect: PhysicalRect, [width, height]: [u32; 2]) -> Option<[u32; 4]> {
    // Check continuous emptiness before outward rounding. Fractional zero-area
    // clips and clips wholly outside the target must never become one pixel.
    let left = rect.x.max(0.0);
    let top = rect.y.max(0.0);
    let right = (rect.x + rect.width).min(f64::from(width));
    let bottom = (rect.y + rect.height).min(f64::from(height));
    if right <= left || bottom <= top {
        return None;
    }
    let x = left.floor() as u32;
    let y = top.floor() as u32;
    Some([x, y, right.ceil() as u32 - x, bottom.ceil() as u32 - y])
}

fn identity(id: ViewId, owner: u64) -> Result<(), Error> {
    if id.owner != owner || id.generation == 0 {
        Err(Error::Identity(id))
    } else {
        Ok(())
    }
}

/// Compile a complete snapshot without touching source geometry or GPU state.
///
/// O(live views + nodes) expected CPU work and metadata memory, bounded before
/// allocation by explicit budgets. No per-point work, callbacks, waits, writes,
/// publication or submission. Every active view must occur exactly once even
/// when its clip is empty. Hidden views can remain live without active payloads.
pub fn compile<'a, C2, C3, D>(
    input: &FigureComposition<'a, C2, C3, D>,
    budget: PlanBudget,
) -> Result<FramePlan<'a, C2, C3, D>, Error> {
    if input.schema_version != 1 {
        return Err(Error::Schema(input.schema_version));
    }
    if input
        .background
        .iter()
        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        || input.background[3] != 1.0
    {
        return Err(Error::Background);
    }
    let target = input.target;
    let [width, height] = target.size;
    if input.owner == 0
        || target.generation == 0
        || width == 0
        || height == 0
        || width > budget.target_dimension
        || height > budget.target_dimension
        || u64::from(width) * u64::from(height) > budget.target_pixels
        || !matches!(target.samples, 1 | 4)
    {
        return Err(Error::Target);
    }
    if input.live.len() > budget.live_views
        || input.views.len() > input.live.len()
        || input.order.len() > budget.nodes
        || input.decorations.len() > budget.nodes
    {
        return Err(Error::Budget);
    }
    let mut live = HashMap::new();
    live.try_reserve(input.live.len())
        .map_err(|_| Error::Allocation)?;
    for entry in input.live {
        identity(entry.id, input.owner)?;
        if live.insert(entry.id.slot, (entry.id, entry.kind)).is_some() {
            return Err(Error::DuplicateSlot(entry.id.slot));
        }
    }
    let mut active = HashMap::new();
    active
        .try_reserve(input.views.len())
        .map_err(|_| Error::Allocation)?;
    for view in input.views {
        identity(view.id, input.owner)?;
        let Some(&(id, kind)) = live.get(&view.id.slot) else {
            return Err(Error::Stale(view.id));
        };
        if id != view.id {
            return Err(Error::Stale(view.id));
        }
        if kind != view.content.kind() {
            return Err(Error::Kind(view.id));
        }
        if !valid_rect(view.viewport) || !valid_rect(view.clip) {
            return Err(Error::Rect(view.id));
        }
        if active.insert(view.id, (view, false)).is_some() {
            return Err(Error::DuplicateView(view.id));
        }
    }
    let mut steps = Vec::new();
    steps
        .try_reserve(input.order.len())
        .map_err(|_| Error::Allocation)?;
    let mut depth_epochs = 0;
    for node in input.order {
        match *node {
            FigureNode::View(id) => {
                identity(id, input.owner)?;
                let Some((view, seen)) = active.get_mut(&id) else {
                    return Err(Error::Reference(id));
                };
                if *seen {
                    return Err(Error::DuplicateNode(id));
                }
                *seen = true;
                let scissor = if view.viewport.width > 0.0 && view.viewport.height > 0.0 {
                    scissor(view.clip, target.size)
                } else {
                    None
                };
                let depth_epoch = if scissor.is_some() && view.content.kind() == ViewKind::Scene3d {
                    let epoch = depth_epochs;
                    depth_epochs += 1;
                    Some(epoch)
                } else {
                    None
                };
                steps.push(PlanStep::View {
                    snapshot: view,
                    scissor,
                    depth_epoch,
                });
            }
            FigureNode::Decoration(index) => {
                let decoration = input
                    .decorations
                    .get(index)
                    .ok_or(Error::Decoration(index))?;
                steps.push(PlanStep::Decoration(decoration));
            }
        }
    }
    // Source order gives a deterministic error when several views are omitted.
    for view in input.views {
        if !active[&view.id].1 {
            return Err(Error::MissingNode(view.id));
        }
    }
    Ok(FramePlan {
        owner: input.owner,
        target,
        revision: input.revision,
        background: input.background,
        steps,
        depth_epochs,
    })
}
