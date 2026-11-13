//! Device-free frame construction shared by the opt-in display and export
//! entries (C04, experimental).
//!
//! The integration entries keep the public product path untouched: they prepare
//! exactly one experimental line frame, encode its compute work, then hand the
//! prepared order, paint and resident geometry to
//! [`TransparentFrameExecutor::encode_frame`]. This module builds those inputs
//! in one place so the offscreen and window routes cannot drift:
//!
//! - [`build_plan`] turns the caller's slot-keyed [`LayerPaint`] list into the
//!   composite plan, deriving geometry kind and clip from the prepared frame;
//! - [`ensure_executor`] creates, resizes or reuses the one executor, and
//!   installs the dash coverage stage the first time a dash artist appears;
//! - [`coverage_sources`] borrows one adapter per frame-order position;
//! - [`schedule_geometry`] pairs those adapters with the plan entries.
//!
//! Nothing here reads pixels back, tessellates, copies points or changes the
//! opaque fast path.

use crate::draw::clip::ClipTarget;
use crate::render::coverage::DEFAULT_COVERAGE_BUDGET_BYTES;
use crate::render::line::{
    CoverageStages, LineCoverageSource, LineFramePlan, LineRenderer, LineSlotKind,
};

use super::super::layer::{
    ArtistLayer, Background, CompositePlan, GeometryKind, LayerPaint, Paint,
};
use super::super::{CompositeError, FrameError, SlotGeometry, TransparentFrameExecutor};
use super::ExecutorConfig;

/// Build the composite plan for one prepared experimental frame.
///
/// `layers` supplies exactly one [`LayerPaint`] per frame slot, in any order.
/// The geometry kind, the clip outcome and the prepared draw count always come
/// from the prepared plan, so a caller cannot schedule a slot as a dash when it
/// is a solid line. A slot with no prepared resident geometry is planned as
/// [`Paint::None`]: the request was hidden, zero width or zero length, so it
/// must perform neither a coverage nor a composite pass.
///
/// # Errors
///
/// [`FrameError::MissingLayer`] for a slot without paint,
/// [`FrameError::UnknownLayerSlot`] for a slot outside the frame,
/// [`FrameError::Composite`] with [`CompositeError::DuplicateSlot`] for a
/// repeated slot, and [`FrameError::MissingOrderEntry`] when the prepared order
/// and its clip plan disagree.
pub(crate) fn build_plan(
    frame: &LineFramePlan,
    layers: &[LayerPaint],
    background: Background,
) -> Result<CompositePlan, FrameError> {
    let by_slot = index_layers(frame.slot_count(), layers)?;
    let mut plan = CompositePlan::new(background);
    for draw_index in 0..frame.ordered_slots().len() {
        let slot = frame
            .slot_at(draw_index)
            .ok_or(FrameError::MissingOrderEntry { index: draw_index })?;
        let clip = frame
            .clip_outcome(draw_index)
            .ok_or(FrameError::MissingOrderEntry { index: draw_index })?;
        let paint = by_slot
            .get(slot as usize)
            .copied()
            .flatten()
            .ok_or(FrameError::MissingLayer { slot })?;
        let kind = frame.slot_kind(slot);
        plan.push(
            ArtistLayer {
                slot,
                paint: if kind.is_some() {
                    paint.paint
                } else {
                    Paint::None
                },
                alpha: paint.alpha,
                geometry: kind.map(geometry_kind).unwrap_or(GeometryKind::Line),
            },
            clip,
        )?;
    }
    Ok(plan)
}

/// Index the caller's layer paints by slot and reject holes.
fn index_layers(
    slot_count: usize,
    layers: &[LayerPaint],
) -> Result<Vec<Option<&LayerPaint>>, FrameError> {
    let mut by_slot: Vec<Option<&LayerPaint>> = vec![None; slot_count];
    for layer in layers {
        let index = layer.slot as usize;
        if index >= slot_count {
            return Err(FrameError::UnknownLayerSlot { slot: layer.slot });
        }
        if by_slot[index].is_some() {
            return Err(FrameError::Composite(CompositeError::DuplicateSlot {
                slot: layer.slot,
            }));
        }
        by_slot[index] = Some(layer);
    }
    if let Some(slot) = by_slot.iter().position(Option::is_none) {
        return Err(FrameError::MissingLayer { slot: slot as u32 });
    }
    Ok(by_slot)
}

const fn geometry_kind(kind: LineSlotKind) -> GeometryKind {
    match kind {
        LineSlotKind::Line => GeometryKind::Line,
        LineSlotKind::Dash => GeometryKind::Dash,
        LineSlotKind::Curve => GeometryKind::Curve,
    }
}

/// Whether one plan entry is drawable, using the executor's own rule.
fn drawable(plan: &CompositePlan, index: usize, target: ClipTarget) -> bool {
    plan.entry(index)
        .is_some_and(|entry| CompositePlan::drawable(entry, target).is_ok())
}

/// Target identity the integration route asks the executor to own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExecutorTarget {
    /// Physical width in pixels.
    pub(crate) width: u32,
    /// Physical height in pixels.
    pub(crate) height: u32,
    /// Coverage sample count.
    pub(crate) sample_count: u32,
    /// Scene background.
    pub(crate) background: Background,
}

/// Reuse, resize or create the single executor for this target.
///
/// The returned reference is the one executor this route owns. Publication
/// says only that the executor exists: the window route must still ask
/// `TransparentFrameExecutor::present_ready` before presenting, because a
/// failed `configure_present` leaves an existing executor without an adapter.
///
/// # Errors
///
/// [`FrameError`] from executor creation, from installing the dash coverage
/// stage, or [`FrameError::Coverage`] / [`FrameError::Composite`] when the
/// target or pipeline creation fails.
///
/// Coverage byte budget for a new executor.
///
/// `GX_COVERAGE_BUDGET_BYTES` shrinks the budget for a diagnostic fallback run;
/// the environment is read only when an executor is created. The value never
/// changes the image contract: it only selects between the per-layer, atlas and
/// sequential coverage layouts.
fn coverage_budget_bytes() -> u64 {
    std::env::var("GX_COVERAGE_BUDGET_BYTES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_COVERAGE_BUDGET_BYTES)
}

pub(crate) fn ensure_executor<'a>(
    slot: &'a mut Option<TransparentFrameExecutor>,
    device: &wgpu::Device,
    line: &LineRenderer,
    target: ExecutorTarget,
    frame: &LineFramePlan,
) -> Result<&'a mut TransparentFrameExecutor, FrameError> {
    let current = slot.as_ref().is_some_and(|executor| {
        executor.width() == target.width
            && executor.height() == target.height
            && executor.sample_count() == target.sample_count
            && executor.background() == target.background
    });
    if !current {
        let executor = TransparentFrameExecutor::new(
            device,
            ExecutorConfig {
                width: target.width,
                height: target.height,
                sample_count: target.sample_count,
                background: target.background,
                coverage_budget_bytes: coverage_budget_bytes(),
            },
            line.stroke_bind_group_layout(),
            line.dash_render_layout(),
        )?;
        *slot = Some(executor);
    }
    let executor = slot.as_mut().ok_or(FrameError::Released)?;
    if frame.has_dash() {
        executor.install_dash_coverage(device, line.dash_render_layout())?;
    }
    Ok(executor)
}

/// One coverage encoder per frame-order position.
///
/// The sources borrow the renderer, the prepared plan and the frame-local
/// stages; keep them alive until `encode_frame` returns.
pub(crate) fn coverage_sources<'a>(
    line: &'a LineRenderer,
    frame: &'a LineFramePlan,
    stages: &'a CoverageStages,
    len: usize,
) -> Vec<LineCoverageSource<'a>> {
    (0..len)
        .map(|draw_index| LineCoverageSource::new(line, frame, stages, draw_index))
        .collect()
}

/// Pair every plan entry with its resident geometry source.
///
/// Drawable entries get the prepared slot's kind and planned draw count; a
/// skipped entry gets `None`, which the schedule requires.
///
/// # Errors
///
/// [`FrameError::GeometryLengthMismatch`] when there are fewer sources than
/// plan entries and [`FrameError::MissingGeometry`] when a drawable entry's slot
/// prepared nothing.
pub(crate) fn schedule_geometry<'a>(
    plan: &CompositePlan,
    frame: &LineFramePlan,
    sources: &'a [LineCoverageSource<'a>],
    target: ClipTarget,
) -> Result<Vec<Option<SlotGeometry<'a>>>, FrameError> {
    if sources.len() < plan.entries().len() {
        return Err(FrameError::GeometryLengthMismatch {
            geometry: sources.len(),
            plan: plan.entries().len(),
        });
    }
    let mut geometry = Vec::with_capacity(plan.entries().len());
    for (index, (entry, source)) in plan.entries().iter().zip(sources).enumerate() {
        if !drawable(plan, index, target) {
            geometry.push(None);
            continue;
        }
        let slot = entry.layer.slot;
        let kind = frame
            .slot_kind(slot)
            .ok_or(FrameError::MissingGeometry { slot })?;
        geometry.push(Some(SlotGeometry {
            slot,
            kind: geometry_kind(kind),
            planned_draws: frame.slot_planned_draws(slot).unwrap_or(0),
            encoder: source,
        }));
    }
    Ok(geometry)
}

#[cfg(test)]
mod tests {
    use super::{ExecutorTarget, index_layers};
    use crate::render::composite::{
        Background, CompositeError, FrameError, LayerPaint, Paint, Srgba8,
    };

    fn paint(slot: u32) -> LayerPaint {
        LayerPaint {
            slot,
            paint: Paint::Color(Srgba8 {
                r: 214,
                g: 39,
                b: 40,
                a: 255,
            }),
            alpha: None,
        }
    }

    #[test]
    fn layer_paints_are_indexed_by_slot_in_any_order() {
        let layers = [paint(2), paint(0), paint(1)];
        let by_slot = match index_layers(3, &layers) {
            Ok(by_slot) => by_slot,
            Err(error) => panic!("layer paints rejected: {error}"),
        };
        assert_eq!(by_slot.len(), 3);
        assert_eq!(by_slot[0].map(|layer| layer.slot), Some(0));
        assert_eq!(by_slot[1].map(|layer| layer.slot), Some(1));
        assert_eq!(by_slot[2].map(|layer| layer.slot), Some(2));
    }

    #[test]
    fn layer_paints_reject_holes_unknown_slots_and_repeats() {
        assert!(matches!(
            index_layers(3, &[paint(0), paint(2)]),
            Err(FrameError::MissingLayer { slot: 1 })
        ));
        assert!(matches!(
            index_layers(2, &[paint(0), paint(2)]),
            Err(FrameError::UnknownLayerSlot { slot: 2 })
        ));
        assert!(matches!(
            index_layers(2, &[paint(0), paint(0)]),
            Err(FrameError::Composite(CompositeError::DuplicateSlot {
                slot: 0
            }))
        ));
    }

    #[test]
    fn executor_target_identity_includes_the_background() {
        let white = ExecutorTarget {
            width: 640,
            height: 480,
            sample_count: 4,
            background: Background::WHITE,
        };
        let transparent = ExecutorTarget {
            background: Background::TRANSPARENT,
            ..white
        };
        assert_ne!(white, transparent);
    }
}
