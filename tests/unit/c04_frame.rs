//! C04 unified frame metadata contracts.
//!
//! Source only; every case is unrun. Device creation, GPU rendering and
//! benchmarks require separate authorization. The cases cover the pure frame
//! plan: slot/request mapping, Matplotlib-compatible order, per-slot clip
//! actions and typed rejection. Renderer instance, generation and resize
//! binding are covered by in-crate unit tests in `render/line/frame.rs`,
//! because an integration test cannot construct a `wgpu` device without a
//! dev-dependency.

use matplotlib_gx_core::draw::clip::{
    ClipError, ClipOutcome, ClipRect, ClipTarget, ScissorAction, ScissorRect,
};
use matplotlib_gx_core::draw::frame::{FrameError, FrameSlot, FrameTarget, plan_frame};
use matplotlib_gx_core::draw::order::OrderError;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn target() -> Result<ClipTarget, ClipError> {
    ClipTarget::new(640, 480)
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<ClipRect, ClipError> {
    ClipRect::from_display_pixels(x0, y0, x1, y1)
}

fn slot(
    slot: u32,
    target: FrameTarget,
    zorder: f64,
    insertion_index: u64,
    clip: Option<ClipRect>,
) -> FrameSlot {
    FrameSlot {
        slot,
        target,
        zorder,
        insertion_index,
        clip,
    }
}

#[test]
fn line_path_line_follows_zorder_across_kinds() -> TestResult {
    // slot 0 Line2D z=2.0, slot 1 Path2D z=1.0, slot 2 Line2D z=1.5.
    let slots = [
        slot(0, FrameTarget::Line(0), 2.0, 0, None),
        slot(1, FrameTarget::Path(0), 1.0, 1, None),
        slot(2, FrameTarget::Line(1), 1.5, 2, None),
    ];
    let plan = plan_frame(target()?, 2, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[1, 2, 0]);
    assert_eq!(plan.target(1), Some(FrameTarget::Path(0)));
    assert_eq!(plan.target(2), Some(FrameTarget::Line(1)));
    Ok(())
}

#[test]
fn equal_zorder_keeps_insertion_order() -> TestResult {
    let slots = [
        slot(0, FrameTarget::Line(0), 1.0, 20, None),
        slot(1, FrameTarget::Path(0), 1.0, 10, None),
        slot(2, FrameTarget::Line(1), 1.0, 30, None),
    ];
    let plan = plan_frame(target()?, 2, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[1, 0, 2]);
    Ok(())
}

#[test]
fn signed_zero_zorder_is_equal() -> TestResult {
    let slots = [
        slot(0, FrameTarget::Line(0), -0.0, 5, None),
        slot(1, FrameTarget::Path(0), 0.0, 1, None),
    ];
    let plan = plan_frame(target()?, 1, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[1, 0]);
    Ok(())
}

#[test]
fn empty_slot_is_skipped_and_unclipped_restores() -> TestResult {
    let zero = rect(10.0, 10.0, 10.0, 50.0)?;
    let slots = [
        slot(0, FrameTarget::Line(0), 1.0, 0, None),
        slot(1, FrameTarget::Line(1), 0.5, 1, Some(zero)),
    ];
    let plan = plan_frame(target()?, 2, 0, &slots)?;
    assert_eq!(plan.ordered_slots(), &[1, 0]);
    assert_eq!(plan.clip_action(0)?, ScissorAction::SkipDraw);
    assert_eq!(
        plan.clip_action(1)?,
        ScissorAction::Set(ScissorRect::full(target()?))
    );
    assert_eq!(plan.slot(1).map(|entry| entry.slot), Some(1));
    Ok(())
}

#[test]
fn alternating_clips_set_and_restore_scissor() -> TestResult {
    let left = rect(10.0, 10.0, 100.0, 100.0)?;
    let right = rect(200.0, 50.0, 300.0, 150.0)?;
    let slots = [
        slot(0, FrameTarget::Line(0), 0.0, 0, Some(left)),
        slot(1, FrameTarget::Path(0), 1.0, 1, None),
        slot(2, FrameTarget::Line(1), 2.0, 2, Some(right)),
    ];
    let plan = plan_frame(target()?, 2, 1, &slots)?;
    // y flip: display (10,10)-(100,100) -> top-left (10, 380, 90, 90).
    assert_eq!(
        plan.clip_action(0)?,
        ScissorAction::Set(ScissorRect::new(10, 380, 90, 90)?)
    );
    assert_eq!(
        plan.clip_action(1)?,
        ScissorAction::Set(ScissorRect::full(target()?))
    );
    // display (200,50)-(300,150) -> top-left (200, 330, 100, 100).
    assert_eq!(
        plan.clip_action(2)?,
        ScissorAction::Set(ScissorRect::new(200, 330, 100, 100)?)
    );
    Ok(())
}

#[test]
fn all_empty_slots_keep_the_frame_and_skip_every_draw() -> TestResult {
    let zero_a = rect(0.0, 0.0, 0.0, 10.0)?;
    let zero_b = rect(5.0, 20.0, 5.0, 30.0)?;
    let slots = [
        slot(0, FrameTarget::Line(0), 0.0, 0, Some(zero_a)),
        slot(1, FrameTarget::Path(0), 1.0, 1, Some(zero_b)),
    ];
    let plan = plan_frame(target()?, 1, 1, &slots)?;
    // Both slots stay in the plan, both actions skip, and the outer pass still
    // performs its single unconditional clear (offscreen/draw.rs).
    assert_eq!(plan.len(), 2);
    assert_eq!(plan.clip_action(0)?, ScissorAction::SkipDraw);
    assert_eq!(plan.clip_action(1)?, ScissorAction::SkipDraw);
    assert!(
        plan.clips()
            .outcomes()
            .iter()
            .all(|outcome| *outcome == ClipOutcome::Empty)
    );
    Ok(())
}

#[test]
fn ordered_slot_and_clip_queries_share_one_plan() -> TestResult {
    let left = rect(10.0, 10.0, 100.0, 100.0)?;
    let slots = [
        slot(0, FrameTarget::Line(0), 2.0, 0, None),
        slot(1, FrameTarget::Path(0), 1.0, 1, Some(left)),
    ];
    let plan = plan_frame(target()?, 1, 1, &slots)?;
    assert_eq!(plan.ordered_slots(), &[1, 0]);
    assert_eq!(plan.slot_at(0), Some(1));
    assert_eq!(plan.slot_at(1), Some(0));
    assert_eq!(plan.slot_at(2), None);
    assert_eq!(plan.clip_target(), target()?);
    assert_eq!(
        plan.clip_outcome(0),
        Some(ClipOutcome::Scissor(ScissorRect::new(10, 380, 90, 90)?))
    );
    assert_eq!(plan.clip_outcome(1), Some(ClipOutcome::Unclipped));
    assert_eq!(plan.clip_outcome(2), None);
    Ok(())
}

#[test]
fn explicit_target_mapping_ignores_metadata_order() -> TestResult {
    let slots = [
        slot(2, FrameTarget::Path(0), 0.0, 0, None),
        slot(0, FrameTarget::Line(0), 1.0, 1, None),
        slot(1, FrameTarget::Line(1), 2.0, 2, None),
    ];
    let plan = plan_frame(target()?, 2, 1, &slots)?;
    assert_eq!(plan.line_slot(0), Some(0));
    assert_eq!(plan.line_slot(1), Some(1));
    assert_eq!(plan.path_slot(0), Some(2));
    assert_eq!(plan.ordered_slots(), &[2, 0, 1]);
    Ok(())
}

#[test]
fn duplicate_slot_is_rejected() -> TestResult {
    let slots = [
        slot(0, FrameTarget::Line(0), 0.0, 0, None),
        slot(0, FrameTarget::Path(0), 1.0, 1, None),
    ];
    assert_eq!(
        plan_frame(target()?, 1, 1, &slots),
        Err(FrameError::DuplicateSlot { slot: 0 })
    );
    Ok(())
}

#[test]
fn target_mapping_errors_are_typed() -> TestResult {
    let duplicate = [
        slot(0, FrameTarget::Line(0), 0.0, 0, None),
        slot(1, FrameTarget::Line(0), 1.0, 1, None),
    ];
    assert_eq!(
        plan_frame(target()?, 2, 0, &duplicate),
        Err(FrameError::DuplicateLineTarget { index: 0 })
    );
    let out_of_range = [slot(0, FrameTarget::Line(1), 0.0, 0, None)];
    assert_eq!(
        plan_frame(target()?, 1, 0, &out_of_range),
        Err(FrameError::LineIndexOutOfRange {
            index: 1,
            line_count: 1
        })
    );
    assert_eq!(
        plan_frame(target()?, 1, 1, &duplicate[..1]),
        Err(FrameError::SlotCountMismatch {
            expected: 2,
            actual: 1
        })
    );
    Ok(())
}

#[test]
fn slot_errors_are_typed() -> TestResult {
    let slots = [slot(2, FrameTarget::Line(0), 0.0, 0, None)];
    assert_eq!(
        plan_frame(target()?, 1, 0, &slots),
        Err(FrameError::SlotOutOfRange {
            slot: 2,
            slot_count: 1
        })
    );
    let empty = plan_frame(target()?, 0, 0, &[])?;
    assert!(empty.is_empty());
    Ok(())
}

#[test]
fn non_finite_zorder_is_rejected() -> TestResult {
    for zorder in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let slots = [slot(0, FrameTarget::Line(0), zorder, 0, None)];
        match plan_frame(target()?, 1, 0, &slots) {
            Err(FrameError::Order(OrderError::NonFiniteZOrder { slot: 0, .. })) => {}
            other => return Err(format!("unexpected result for {zorder}: {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn plan_is_a_snapshot() -> TestResult {
    let mut slots = vec![
        slot(0, FrameTarget::Line(0), 1.0, 0, None),
        slot(1, FrameTarget::Path(0), 0.0, 1, None),
    ];
    let plan = plan_frame(target()?, 1, 1, &slots)?;
    slots[0].zorder = -10.0;
    slots[1].clip = Some(rect(0.0, 0.0, 10.0, 10.0)?);
    assert_eq!(plan.ordered_slots(), &[1, 0]);
    assert_eq!(
        plan.clip_action(0)?,
        ScissorAction::Set(ScissorRect::full(target()?))
    );
    Ok(())
}
