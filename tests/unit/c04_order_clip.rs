//! C04 draw order and rectangle clip cross-module contracts.
//!
//! Source only; every case is unrun. The product crate compiles this file once
//! its `[[test]]` target is registered; until then the standalone package under
//! `experiments/2026-11-12-c04-order-clip/` compiles the same file with
//! `cargo check --tests`.
//!
//! The rule under test is the composition the renderer will run:
//!
//! ```text
//! OrderEntry[] --plan_order--> OrderPlan::slots() (draw order)
//!              --per-slot ClipRequest in that same order--> resolve_clip
//!              --ClipPlan::action_for_slot(index, slot, target)--> Set / SkipDraw
//! ```
//!
//! The separate-list path uses `action_for_slot`, which rejects a plan built for
//! another order. The bundled path (`FramePlan`, which owns both lists) uses
//! `action(index, target)`; the pairing there is structural, and the cases at the
//! end exercise it through `plan_frame`.
//!
//! The two modules are individually correct; these cases fail if the caller
//! pairs one Artist's draws with another Artist's clip, forgets to restore the
//! full scissor after a clip, or lets an empty clip turn into an unclipped draw.
//!
//! Source commit: `../matplotlib` `d3ca9172e392048ec242b90e8423e88d1a3000b2`,
//! `axes/_base.py::_AxesBase.draw` for zorder and child-list order,
//! `src/_backend_agg.h::RendererAgg::set_clipbox` for the pixel rectangle.

use matplotlib_gx_core::draw::clip::{
    ClipError, ClipOutcome, ClipPlan, ClipRect, ClipRequest, ClipTarget, ScissorAction,
    ScissorRect, resolve_clip,
};
use matplotlib_gx_core::draw::frame::{FrameError, FrameSlot, FrameTarget, plan_frame};
use matplotlib_gx_core::draw::order::{OrderEntry, OrderPlan, plan_order};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn entry(slot: u32, zorder: f64, insertion_index: u64) -> OrderEntry {
    OrderEntry {
        slot,
        zorder,
        insertion_index,
    }
}

fn target(width: u32, height: u32) -> Result<ClipTarget, Box<dyn std::error::Error>> {
    Ok(ClipTarget::new(width, height)?)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<ClipRect, Box<dyn std::error::Error>> {
    Ok(ClipRect::from_display_pixels(x0, y0, x1, y1)?)
}

fn scissor(
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<ScissorRect, Box<dyn std::error::Error>> {
    Ok(ScissorRect::new(x, y, width, height)?)
}

fn clipped(slot: u32, rect: ClipRect) -> (u32, Option<ClipRect>) {
    (slot, Some(rect))
}

fn unclipped(slot: u32) -> (u32, Option<ClipRect>) {
    (slot, None)
}

/// The renderer composition: order first, clip requests in that exact order.
///
/// Extra clip entries (for filtered or invisible artists) are ignored, exactly
/// as a per-slot table would be after filtering. A missing entry for an ordered
/// slot is a test-setup error.
fn compose(
    target: ClipTarget,
    entries: &[OrderEntry],
    clips: &[(u32, Option<ClipRect>)],
) -> Result<(OrderPlan, ClipPlan), Box<dyn std::error::Error>> {
    let order = plan_order(entries)?;
    let mut requests = Vec::with_capacity(order.slots().len());
    for slot in order.slots() {
        let (_, rect) = clips
            .iter()
            .find(|(candidate, _)| candidate == slot)
            .ok_or_else(|| format!("no clip entry for slot {slot}"))?;
        requests.push(ClipRequest {
            slot: *slot,
            rect: *rect,
        });
    }
    let plan = resolve_clip(target, order.slots(), &requests)?;
    Ok((order, plan))
}

fn actions_for(
    plan: &ClipPlan,
    target: ClipTarget,
    slots: &[u32],
) -> Result<Vec<ScissorAction>, Box<dyn std::error::Error>> {
    let mut actions = Vec::with_capacity(slots.len());
    for (index, slot) in slots.iter().enumerate() {
        actions.push(plan.action_for_slot(index, *slot, target)?);
    }
    Ok(actions)
}

#[test]
fn interleaved_line_path_line_keeps_zorder_and_own_clip() -> TestResult {
    let target = target(640, 480)?;
    let entries = [
        entry(0, 2.0, 0),
        entry(1, 1.0, 1),
        entry(2, -1.5, 2),
        entry(3, 1.0, 3),
        entry(4, 3.0, 4),
    ];
    let clips = [
        clipped(0, rect(100.4, 60.3, 480.7, 420.6)?),
        clipped(1, rect(50.0, 40.0, 300.0, 200.0)?),
        unclipped(2),
        clipped(3, rect(200.0, 300.0, 220.0, 320.0)?),
        clipped(4, rect(-10.0, -10.0, 30.0, 30.0)?),
    ];
    let (order, plan) = compose(target, &entries, &clips)?;
    assert_eq!(order.slots(), &[2, 1, 3, 0, 4]);
    let actions = actions_for(&plan, target, order.slots())?;
    assert_eq!(
        actions,
        vec![
            ScissorAction::Set(scissor(0, 0, 640, 480)?),
            ScissorAction::Set(scissor(50, 280, 250, 160)?),
            ScissorAction::Set(scissor(200, 160, 20, 20)?),
            ScissorAction::Set(scissor(100, 59, 381, 361)?),
            ScissorAction::Set(scissor(0, 450, 30, 30)?),
        ]
    );
    for (index, slot) in order.slots().iter().enumerate() {
        assert_eq!(plan.slot(index), Some(*slot));
    }
    Ok(())
}

#[test]
fn negative_and_equal_zorder_tie_breaks_carry_their_own_clip() -> TestResult {
    let target = target(640, 480)?;
    let entries = [
        entry(7, -1.0, 0),
        entry(3, 0.0, 1),
        entry(4, 0.0, 3),
        entry(5, 0.0, 2),
    ];
    let clips = [
        clipped(7, rect(0.0, 0.0, 10.0, 10.0)?),
        clipped(3, rect(20.0, 20.0, 40.0, 40.0)?),
        clipped(5, rect(60.0, 60.0, 80.0, 80.0)?),
        clipped(4, rect(100.0, 100.0, 140.0, 140.0)?),
    ];
    let (order, plan) = compose(target, &entries, &clips)?;
    assert_eq!(order.slots(), &[7, 3, 5, 4]);
    assert_eq!(
        actions_for(&plan, target, order.slots())?,
        vec![
            ScissorAction::Set(scissor(0, 470, 10, 10)?),
            ScissorAction::Set(scissor(20, 440, 20, 20)?),
            ScissorAction::Set(scissor(60, 400, 20, 20)?),
            ScissorAction::Set(scissor(100, 340, 40, 40)?),
        ]
    );
    Ok(())
}

#[test]
fn clip_requests_not_in_draw_order_are_rejected() -> TestResult {
    let target = target(640, 480)?;
    let entries = [entry(3, 0.0, 0), entry(1, 1.0, 1), entry(2, 2.0, 2)];
    let order = plan_order(&entries)?;
    assert_eq!(order.slots(), &[3, 1, 2]);

    let ascending = [
        ClipRequest {
            slot: 1,
            rect: None,
        },
        ClipRequest {
            slot: 2,
            rect: None,
        },
        ClipRequest {
            slot: 3,
            rect: None,
        },
    ];
    assert_eq!(
        resolve_clip(target, order.slots(), &ascending),
        Err(ClipError::SlotMismatch {
            index: 0,
            expected: 3,
            actual: 1
        })
    );

    let short = [ClipRequest {
        slot: 3,
        rect: None,
    }];
    assert_eq!(
        resolve_clip(target, order.slots(), &short),
        Err(ClipError::SlotCountMismatch {
            ordered: 3,
            requests: 1
        })
    );

    let duplicated = [3, 3, 2];
    assert_eq!(
        resolve_clip(
            target,
            &duplicated,
            &[
                ClipRequest {
                    slot: 3,
                    rect: None
                },
                ClipRequest {
                    slot: 3,
                    rect: None
                },
                ClipRequest {
                    slot: 2,
                    rect: None
                },
            ]
        ),
        Err(ClipError::DuplicateSlot { slot: 3 })
    );
    Ok(())
}

#[test]
fn filtered_items_keep_their_slot_ids_and_clips() -> TestResult {
    let target = target(640, 480)?;
    let entries = [entry(0, 2.0, 0), entry(2, 0.0, 1), entry(4, 1.0, 2)];
    let clips = [
        unclipped(1),
        clipped(0, rect(10.0, 10.0, 50.0, 50.0)?),
        unclipped(2),
        clipped(4, rect(100.0, 100.0, 200.0, 200.0)?),
        unclipped(3),
    ];
    let (order, plan) = compose(target, &entries, &clips)?;
    assert_eq!(order.slots(), &[2, 4, 0]);
    assert_eq!(plan.len(), 3);
    // Clip rect (10,10)-(50,50) is display pixels with +y up on a 480 row
    // target: rows 480-50=430 through 480-10=470, so the scissor is y=430.
    assert_eq!(
        actions_for(&plan, target, order.slots())?,
        vec![
            ScissorAction::Set(scissor(0, 0, 640, 480)?),
            ScissorAction::Set(scissor(100, 280, 100, 100)?),
            ScissorAction::Set(scissor(10, 430, 40, 40)?),
        ]
    );
    assert_eq!(
        plan.action_for_slot(0, 1, target),
        Err(ClipError::StaleSlot {
            index: 0,
            planned: 2,
            current: 1
        })
    );
    assert_eq!(
        plan.action_for_slot(0, 3, target),
        Err(ClipError::StaleSlot {
            index: 0,
            planned: 2,
            current: 3
        })
    );
    Ok(())
}

#[test]
fn all_empty_frame_encodes_no_draw_and_never_restores_the_full_canvas() -> TestResult {
    let target = target(640, 480)?;
    let entries = [entry(0, 0.0, 0), entry(1, 1.0, 1), entry(2, 2.0, 2)];
    let clips = [
        clipped(0, rect(700.0, 0.0, 800.0, 10.0)?),
        clipped(1, rect(10.0, -100.0, 100.0, -10.0)?),
        clipped(2, rect(10.0, 500.0, 100.0, 600.0)?),
    ];
    let (order, plan) = compose(target, &entries, &clips)?;
    let actions = actions_for(&plan, target, order.slots())?;
    assert_eq!(
        actions,
        vec![
            ScissorAction::SkipDraw,
            ScissorAction::SkipDraw,
            ScissorAction::SkipDraw
        ]
    );
    let mut scissor_calls = 0;
    for action in &actions {
        if let ScissorAction::Set(_) = action {
            scissor_calls += 1;
        }
    }
    assert_eq!(scissor_calls, 0);
    let full = ScissorRect::full(target);
    assert!(
        actions
            .iter()
            .all(|action| *action != ScissorAction::Set(full))
    );
    Ok(())
}

#[test]
fn half_pixel_edges_and_reversed_bounds_resolve_per_slot() -> TestResult {
    let target = target(640, 480)?;
    let entries = [
        entry(0, 0.0, 0),
        entry(1, 1.0, 1),
        entry(2, 2.0, 2),
        entry(3, 3.0, 3),
        entry(4, 4.0, 4),
        entry(5, 5.0, 5),
    ];
    let clips = [
        clipped(0, rect(10.0, 10.0, 10.49, 100.0)?),
        clipped(1, rect(20.0, 10.0, 20.5, 100.0)?),
        clipped(2, rect(30.0, 10.0, 30.51, 100.0)?),
        clipped(3, rect(100.0, 100.0, 60.0, 60.0)?),
        clipped(4, rect(700.0, 0.0, 800.0, 10.0)?),
        unclipped(5),
    ];
    let (order, plan) = compose(target, &entries, &clips)?;
    assert_eq!(order.slots(), &[0, 1, 2, 3, 4, 5]);
    assert_eq!(
        plan.outcomes(),
        &[
            ClipOutcome::Empty,
            ClipOutcome::Scissor(scissor(20, 380, 1, 90)?),
            ClipOutcome::Scissor(scissor(30, 380, 1, 90)?),
            ClipOutcome::Scissor(scissor(60, 380, 40, 40)?),
            ClipOutcome::Empty,
            ClipOutcome::Unclipped,
        ]
    );
    Ok(())
}

#[test]
fn same_size_reorder_rejects_the_stale_plan_and_keeps_clips_apart() -> TestResult {
    let canvas = target(640, 480)?;
    let entries = [entry(0, 0.0, 0), entry(1, 1.0, 1)];
    let clips = [
        clipped(0, rect(10.0, 10.0, 60.0, 60.0)?),
        clipped(1, rect(100.0, 100.0, 200.0, 200.0)?),
    ];
    let (order, first) = compose(canvas, &entries, &clips)?;
    assert_eq!(order.slots(), &[0, 1]);
    assert_eq!(
        first.action(0, canvas)?,
        ScissorAction::Set(scissor(10, 420, 50, 50)?)
    );

    let reordered_entries = [entry(1, 0.0, 0), entry(0, 1.0, 1)];
    let (new_order, second) = compose(canvas, &reordered_entries, &clips)?;
    assert_eq!(new_order.slots(), &[1, 0]);
    assert_eq!(
        first.action_for_slot(0, new_order.slots()[0], canvas),
        Err(ClipError::StaleSlot {
            index: 0,
            planned: 0,
            current: 1
        })
    );
    assert_eq!(
        second.action_for_slot(0, new_order.slots()[0], canvas)?,
        ScissorAction::Set(scissor(100, 280, 100, 100)?)
    );

    let resized = target(1280, 960)?;
    assert_eq!(
        first.action(0, resized),
        Err(ClipError::TargetMismatch {
            resolved: canvas,
            requested: resized
        })
    );
    Ok(())
}

#[test]
fn wide_round_artist_shares_one_outcome_across_body_join_and_cap() -> TestResult {
    let target = target(640, 480)?;
    let entries = [entry(9, 0.0, 0), entry(10, 1.0, 1)];
    let clips = [
        clipped(9, rect(40.0, 40.0, 300.0, 300.0)?),
        clipped(10, rect(320.0, 320.0, 600.0, 460.0)?),
    ];
    let (order, plan) = compose(target, &entries, &clips)?;
    assert_eq!(order.slots(), &[9, 10]);
    assert_eq!(plan.len(), 2);
    let body = plan.action(0, target)?;
    assert_eq!(body, ScissorAction::Set(scissor(40, 180, 260, 260)?));
    for _ in 0..5 {
        assert_eq!(plan.action(0, target)?, body);
    }
    assert_eq!(
        plan.action(1, target)?,
        ScissorAction::Set(scissor(320, 20, 280, 140)?)
    );
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(40, 180, 260, 260)?))
    );
    Ok(())
}

#[test]
fn empty_frame_yields_empty_plans() -> TestResult {
    let target = target(640, 480)?;
    let (order, plan) = compose(target, &[], &[])?;
    assert!(order.is_empty());
    assert!(plan.is_empty());
    assert_eq!(plan.len(), 0);
    assert!(actions_for(&plan, target, order.slots())?.is_empty());
    Ok(())
}

#[test]
fn frame_plan_pairs_each_request_with_its_own_clip() -> TestResult {
    let target = target(640, 480)?;
    let slots = [
        FrameSlot {
            slot: 0,
            target: FrameTarget::Path(0),
            zorder: 2.0,
            insertion_index: 0,
            clip: Some(rect(100.4, 60.3, 480.7, 420.6)?),
        },
        FrameSlot {
            slot: 1,
            target: FrameTarget::Line(0),
            zorder: 1.0,
            insertion_index: 1,
            clip: Some(rect(50.0, 40.0, 300.0, 200.0)?),
        },
        FrameSlot {
            slot: 2,
            target: FrameTarget::Line(1),
            zorder: -1.5,
            insertion_index: 2,
            clip: None,
        },
    ];
    let plan = plan_frame(target, 2, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[2, 1, 0]);
    assert_eq!(plan.line_slot(0), Some(1));
    assert_eq!(plan.line_slot(1), Some(2));
    assert_eq!(plan.path_slot(0), Some(0));
    assert_eq!(plan.target(0), Some(FrameTarget::Path(0)));
    let actions = (0..plan.len())
        .map(|index| plan.clip_action(index))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        actions,
        vec![
            ScissorAction::Set(scissor(0, 0, 640, 480)?),
            ScissorAction::Set(scissor(50, 280, 250, 160)?),
            ScissorAction::Set(scissor(100, 59, 381, 361)?),
        ]
    );
    Ok(())
}

#[test]
fn frame_plan_rejects_two_slots_drawing_one_request() -> TestResult {
    let target = target(640, 480)?;
    let slots = [
        FrameSlot {
            slot: 0,
            target: FrameTarget::Line(0),
            zorder: 0.0,
            insertion_index: 0,
            clip: None,
        },
        FrameSlot {
            slot: 1,
            target: FrameTarget::Line(0),
            zorder: 1.0,
            insertion_index: 1,
            clip: None,
        },
    ];
    assert_eq!(
        plan_frame(target, 2, 0, &slots),
        Err(FrameError::DuplicateLineTarget { index: 0 })
    );
    Ok(())
}

#[test]
fn frame_plan_after_filtering_keeps_request_slots_and_clips() -> TestResult {
    let target = target(640, 480)?;
    let slots = [
        FrameSlot {
            slot: 0,
            target: FrameTarget::Path(0),
            zorder: 1.0,
            insertion_index: 0,
            clip: Some(rect(100.0, 100.0, 200.0, 200.0)?),
        },
        FrameSlot {
            slot: 1,
            target: FrameTarget::Line(0),
            zorder: 2.0,
            insertion_index: 1,
            clip: Some(rect(10.0, 10.0, 50.0, 50.0)?),
        },
    ];
    let plan = plan_frame(target, 1, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[0, 1]);
    assert_eq!(plan.line_slot(0), Some(1));
    assert_eq!(plan.path_slot(0), Some(0));
    assert_eq!(
        plan.clip_action(0)?,
        ScissorAction::Set(scissor(100, 280, 100, 100)?)
    );
    // Same flip as above: display y 10..50 on 480 rows is image y 430.
    assert_eq!(
        plan.clip_action(1)?,
        ScissorAction::Set(scissor(10, 430, 40, 40)?)
    );
    Ok(())
}

#[test]
fn frame_plan_empty_clip_first_never_leaks_a_scissor() -> TestResult {
    let target = target(640, 480)?;
    let slots = [
        FrameSlot {
            slot: 0,
            target: FrameTarget::Line(0),
            zorder: 0.0,
            insertion_index: 0,
            clip: Some(rect(10.0, 10.0, 60.0, 60.0)?),
        },
        FrameSlot {
            slot: 1,
            target: FrameTarget::Path(0),
            zorder: 1.0,
            insertion_index: 1,
            clip: None,
        },
        FrameSlot {
            slot: 2,
            target: FrameTarget::Line(1),
            zorder: -1.0,
            insertion_index: 2,
            clip: Some(rect(700.0, 0.0, 800.0, 10.0)?),
        },
        FrameSlot {
            slot: 3,
            target: FrameTarget::Line(2),
            zorder: 2.0,
            insertion_index: 3,
            clip: Some(rect(300.0, 300.0, 400.0, 400.0)?),
        },
    ];
    let plan = plan_frame(target, 3, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[2, 0, 1, 3]);
    let actions = (0..plan.len())
        .map(|index| plan.clip_action(index))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(
        actions,
        vec![
            ScissorAction::SkipDraw,
            ScissorAction::Set(scissor(10, 420, 50, 50)?),
            ScissorAction::Set(scissor(0, 0, 640, 480)?),
            ScissorAction::Set(scissor(300, 80, 100, 100)?),
        ]
    );
    Ok(())
}
