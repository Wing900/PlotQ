//! C04 rectangle clip contracts.
//!
//! Source only; every case is unrun. The workspace registers this file as the
//! `c04_clip_contract` target and the standalone driver under
//! `tmp/c04-clip/driver/` compiles it without the rest of the crate.
//!
//! Contract under test:
//! - [`ClipRect`] is GX display space: bottom-left origin, `+y` up, physical
//!   pixels already scaled by DPI.
//! - [`ClipTarget`] is the physical target size; zero dimensions are rejected.
//! - [`ScissorRect`] is wgpu top-left pixel indices, `+y` down.
//! - Every edge rounds with Agg's `floor(v + 0.5)`; a zero-area or off-canvas
//!   rectangle is `Empty`, never a zero-sized scissor.
//! - `Unclipped` restores the full-target scissor, `Empty` skips the draw, and
//!   one outcome covers every sub-pass of its slot.
//! - `action_for_slot` rejects a plan built for another target size or another
//!   slot order; `action` covers the case where the plan and the ordered slot
//!   list live in one structure.

use matplotlib_gx_core::draw::clip::{
    ClipEdge, ClipError, ClipOutcome, ClipPlan, ClipRect, ClipRequest, ClipTarget, ScissorAction,
    ScissorRect, resolve_clip,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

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

fn clipped(slot: u32, rect: ClipRect) -> ClipRequest {
    ClipRequest {
        slot,
        rect: Some(rect),
    }
}

fn unclipped(slot: u32) -> ClipRequest {
    ClipRequest { slot, rect: None }
}

fn one_slot(
    target: ClipTarget,
    request: ClipRequest,
) -> Result<ClipPlan, Box<dyn std::error::Error>> {
    Ok(resolve_clip(target, &[request.slot], &[request])?)
}

#[test]
fn fully_inside_rect_maps_to_top_left_scissor() -> TestResult {
    let plan = one_slot(
        target(640, 480)?,
        clipped(0, rect(100.0, 50.0, 300.0, 200.0)?),
    )?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(100, 280, 200, 150)?))
    );
    Ok(())
}

#[test]
fn display_y_is_flipped_into_top_left_rows() -> TestResult {
    let plan = one_slot(target(640, 480)?, clipped(0, rect(0.0, 0.0, 10.0, 10.0)?))?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(0, 470, 10, 10)?))
    );
    let plan = one_slot(
        target(640, 480)?,
        clipped(0, rect(0.0, 470.0, 10.0, 480.0)?),
    )?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(0, 0, 10, 10)?))
    );
    Ok(())
}

#[test]
fn rect_partly_outside_is_clamped_to_the_canvas() -> TestResult {
    let plan = one_slot(
        target(640, 480)?,
        clipped(0, rect(-20.0, 20.0, 200.0, 500.0)?),
    )?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(0, 0, 200, 460)?))
    );
    Ok(())
}

#[test]
fn rect_entirely_left_or_right_of_canvas_is_empty() -> TestResult {
    let left = one_slot(
        target(640, 480)?,
        clipped(0, rect(-50.0, -50.0, -10.0, 10.0)?),
    )?;
    assert_eq!(left.outcome(0), Some(ClipOutcome::Empty));
    let right = one_slot(
        target(640, 480)?,
        clipped(0, rect(700.0, 100.0, 800.0, 200.0)?),
    )?;
    assert_eq!(right.outcome(0), Some(ClipOutcome::Empty));
    Ok(())
}

#[test]
fn rect_entirely_below_or_above_canvas_is_empty() -> TestResult {
    let below = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, -100.0, 100.0, -10.0)?),
    )?;
    assert_eq!(below.outcome(0), Some(ClipOutcome::Empty));
    let above = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, 500.0, 100.0, 600.0)?),
    )?;
    assert_eq!(above.outcome(0), Some(ClipOutcome::Empty));
    Ok(())
}

#[test]
fn negative_coordinates_are_clipped_not_wrapped() -> TestResult {
    let plan = one_slot(
        target(640, 480)?,
        clipped(0, rect(-10.0, -20.0, 30.0, 40.0)?),
    )?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(0, 440, 30, 40)?))
    );
    Ok(())
}

#[test]
fn zero_width_or_zero_height_rect_is_empty() -> TestResult {
    let no_width = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, 10.0, 10.0, 100.0)?),
    )?;
    assert_eq!(no_width.outcome(0), Some(ClipOutcome::Empty));
    let no_height = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, 10.0, 100.0, 10.0)?),
    )?;
    assert_eq!(no_height.outcome(0), Some(ClipOutcome::Empty));
    Ok(())
}

#[test]
fn degenerate_rect_never_becomes_a_zero_sized_scissor() -> TestResult {
    let target = target(64, 48)?;
    let cases = [
        rect(0.0, 0.0, 0.0, 0.0)?,
        rect(10.0, 10.0, 10.0, 30.0)?,
        rect(10.0, 10.0, 30.0, 10.0)?,
        rect(-0.6, -0.6, 0.2, 0.2)?,
    ];
    for case in cases {
        let plan = one_slot(target, clipped(0, case))?;
        assert_eq!(plan.outcome(0), Some(ClipOutcome::Empty), "{case:?}");
        assert_eq!(plan.action_for_slot(0, 0, target)?, ScissorAction::SkipDraw);
    }
    Ok(())
}

#[test]
fn non_finite_edges_are_rejected_per_edge() -> TestResult {
    let cases = [
        (f64::NAN, 0.0, 10.0, 10.0, ClipEdge::MinX, true),
        (0.0, f64::INFINITY, 10.0, 10.0, ClipEdge::MinY, false),
        (0.0, 0.0, f64::NEG_INFINITY, 10.0, ClipEdge::MaxX, false),
        (0.0, 0.0, 10.0, f64::NAN, ClipEdge::MaxY, true),
    ];
    for (x0, y0, x1, y1, expected_edge, expected_nan) in cases {
        match ClipRect::from_display_pixels(x0, y0, x1, y1) {
            Err(ClipError::NonFiniteEdge { edge, value }) => {
                assert_eq!(edge, expected_edge);
                assert_eq!(value.is_nan(), expected_nan);
                assert!(!value.is_finite());
            }
            other => return Err(format!("unexpected result for {expected_edge}: {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn invalid_scissor_construction_is_rejected() -> TestResult {
    assert_eq!(
        ScissorRect::new(0, 0, 0, 10),
        Err(ClipError::InvalidScissor {
            x: 0,
            y: 0,
            width: 0,
            height: 10
        })
    );
    assert_eq!(
        ScissorRect::new(0, 0, 10, 0),
        Err(ClipError::InvalidScissor {
            x: 0,
            y: 0,
            width: 10,
            height: 0
        })
    );
    assert_eq!(
        ScissorRect::new(u32::MAX, 0, 2, 1),
        Err(ClipError::InvalidScissor {
            x: u32::MAX,
            y: 0,
            width: 2,
            height: 1
        })
    );
    assert_eq!(
        ScissorRect::new(0, u32::MAX, 1, 2),
        Err(ClipError::InvalidScissor {
            x: 0,
            y: u32::MAX,
            width: 1,
            height: 2
        })
    );
    Ok(())
}

#[test]
fn reversed_edges_are_normalised() -> TestResult {
    let reversed = rect(300.0, 200.0, 100.0, 50.0)?;
    assert_eq!(reversed.min_x(), 100.0);
    assert_eq!(reversed.max_y(), 200.0);
    assert_eq!(reversed.width(), 200.0);
    assert_eq!(reversed.height(), 150.0);
    let forward = one_slot(
        target(640, 480)?,
        clipped(0, rect(100.0, 50.0, 300.0, 200.0)?),
    )?;
    let reversed_plan = one_slot(target(640, 480)?, clipped(0, reversed))?;
    assert_eq!(forward.outcome(0), reversed_plan.outcome(0));
    Ok(())
}

#[test]
fn zero_sized_target_is_rejected() -> TestResult {
    assert_eq!(
        ClipTarget::new(0, 480),
        Err(ClipError::InvalidTarget {
            width: 0,
            height: 480
        })
    );
    assert_eq!(
        ClipTarget::new(640, 0),
        Err(ClipError::InvalidTarget {
            width: 640,
            height: 0
        })
    );
    Ok(())
}

#[test]
fn huge_coordinates_saturate_in_float_before_the_integer_cast() -> TestResult {
    let target = target(640, 480)?;
    let inside = one_slot(target, clipped(0, rect(-1e300, -1e300, 1e300, 1e300)?))?;
    assert_eq!(
        inside.outcome(0),
        Some(ClipOutcome::Scissor(scissor(0, 0, 640, 480)?))
    );
    let outside = one_slot(target, clipped(0, rect(1e300, 1e300, 1e301, 1e301)?))?;
    assert_eq!(outside.outcome(0), Some(ClipOutcome::Empty));
    let negative = one_slot(target, clipped(0, rect(-1e301, -1e301, -1e300, -1e300)?))?;
    assert_eq!(negative.outcome(0), Some(ClipOutcome::Empty));
    Ok(())
}

#[test]
fn maximum_target_size_does_not_overflow_the_scissor_bounds() -> TestResult {
    let target = target(u32::MAX, u32::MAX)?;
    let plan = one_slot(target, clipped(0, rect(-1.0, -1.0, 1e10, 1e10)?))?;
    let rect = match plan.outcome(0) {
        Some(ClipOutcome::Scissor(rect)) => rect,
        other => return Err(format!("expected scissor, got {other:?}").into()),
    };
    assert_eq!(rect.as_wgpu_tuple(), (0, 0, u32::MAX, u32::MAX));
    assert_eq!(rect.right(), u32::MAX);
    assert_eq!(rect.bottom(), u32::MAX);
    Ok(())
}

#[test]
fn clip_rect_is_physical_pixels_and_is_never_rescaled() -> TestResult {
    let small = one_slot(target(200, 200)?, clipped(0, rect(0.0, 0.0, 100.0, 100.0)?))?;
    let large = one_slot(target(400, 400)?, clipped(0, rect(0.0, 0.0, 100.0, 100.0)?))?;
    for plan in [small, large] {
        match plan.outcome(0) {
            Some(ClipOutcome::Scissor(rect)) => {
                assert_eq!(rect.width(), 100);
                assert_eq!(rect.height(), 100);
            }
            other => return Err(format!("expected scissor, got {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn stale_plan_rejects_a_resized_target() -> TestResult {
    let resolved = target(640, 480)?;
    let plan = one_slot(resolved, clipped(0, rect(10.0, 10.0, 110.0, 110.0)?))?;
    let resized = target(1280, 960)?;
    assert_eq!(
        plan.action_for_slot(0, 0, resized),
        Err(ClipError::TargetMismatch {
            resolved,
            requested: resized
        })
    );
    Ok(())
}

#[test]
fn reordered_frame_at_the_same_size_rejects_the_old_plan() -> TestResult {
    let target = target(640, 480)?;
    let requests = [clipped(0, rect(10.0, 10.0, 60.0, 60.0)?), unclipped(1)];
    let old = resolve_clip(target, &[0, 1], &requests)?;
    assert_eq!(
        old.action_for_slot(0, 0, target)?,
        ScissorAction::Set(scissor(10, 420, 50, 50)?)
    );
    let reordered = [1, 0];
    let fresh = resolve_clip(
        target,
        &reordered,
        &[unclipped(1), clipped(0, rect(10.0, 10.0, 60.0, 60.0)?)],
    )?;
    assert_eq!(fresh.slot(0), Some(1));
    assert_eq!(
        old.action_for_slot(0, reordered[0], target),
        Err(ClipError::StaleSlot {
            index: 0,
            planned: 0,
            current: 1
        })
    );
    assert_eq!(
        fresh.action_for_slot(0, reordered[0], target)?,
        ScissorAction::Set(scissor(0, 0, 640, 480)?)
    );
    Ok(())
}

#[test]
fn resize_re_solves_with_the_recomputed_physical_rect() -> TestResult {
    let small = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, 10.0, 110.0, 110.0)?),
    )?;
    assert_eq!(
        small.outcome(0),
        Some(ClipOutcome::Scissor(scissor(10, 370, 100, 100)?))
    );
    let large = one_slot(
        target(1280, 960)?,
        clipped(0, rect(20.0, 20.0, 220.0, 220.0)?),
    )?;
    assert_eq!(
        large.outcome(0),
        Some(ClipOutcome::Scissor(scissor(20, 740, 200, 200)?))
    );
    Ok(())
}

#[test]
fn alternating_clip_unclipped_and_empty_never_leaks_state() -> TestResult {
    let target = target(640, 480)?;
    let first = rect(10.0, 20.0, 110.0, 120.0)?;
    let second = rect(200.0, 220.0, 300.0, 320.0)?;
    let requests = [
        clipped(0, first),
        unclipped(1),
        clipped(2, rect(50.0, 50.0, 50.0, 200.0)?),
        clipped(3, second),
        unclipped(4),
    ];
    let slots = [0, 1, 2, 3, 4];
    let plan = resolve_clip(target, &slots, &requests)?;
    assert_eq!(
        plan.action_for_slot(0, 0, target)?,
        ScissorAction::Set(scissor(10, 360, 100, 100)?)
    );
    assert_eq!(
        plan.action_for_slot(1, 1, target)?,
        ScissorAction::Set(scissor(0, 0, 640, 480)?)
    );
    assert_eq!(plan.action_for_slot(2, 2, target)?, ScissorAction::SkipDraw);
    assert_eq!(
        plan.action_for_slot(3, 3, target)?,
        ScissorAction::Set(scissor(200, 160, 100, 100)?)
    );
    assert_eq!(
        plan.action_for_slot(4, 4, target)?,
        ScissorAction::Set(scissor(0, 0, 640, 480)?)
    );
    Ok(())
}

#[test]
fn unclipped_slot_restores_the_full_target_scissor() -> TestResult {
    let target = target(640, 480)?;
    let plan = one_slot(target, unclipped(7))?;
    assert_eq!(plan.outcome(0), Some(ClipOutcome::Unclipped));
    assert_eq!(
        plan.action_for_slot(0, 7, target)?,
        ScissorAction::Set(scissor(0, 0, 640, 480)?)
    );
    Ok(())
}

#[test]
fn empty_slot_skips_the_draw_instead_of_unclipping() -> TestResult {
    let target = target(640, 480)?;
    let plan = one_slot(target, clipped(0, rect(700.0, 0.0, 800.0, 10.0)?))?;
    assert_eq!(plan.outcome(0), Some(ClipOutcome::Empty));
    assert_eq!(plan.action_for_slot(0, 0, target)?, ScissorAction::SkipDraw);
    assert_ne!(
        plan.action_for_slot(0, 0, target)?,
        ScissorAction::Set(scissor(0, 0, 640, 480)?)
    );
    Ok(())
}

#[test]
fn full_canvas_rect_is_a_scissor_with_the_same_effect_as_unclipped() -> TestResult {
    let target = target(640, 480)?;
    let plan = one_slot(target, clipped(0, rect(0.0, 0.0, 640.0, 480.0)?))?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(0, 0, 640, 480)?))
    );
    assert_eq!(
        plan.action_for_slot(0, 0, target)?,
        ScissorAction::Set(scissor(0, 0, 640, 480)?)
    );
    let unclipped_plan = one_slot(target, unclipped(0))?;
    assert_eq!(
        unclipped_plan.action_for_slot(0, 0, target)?,
        plan.action_for_slot(0, 0, target)?
    );
    Ok(())
}

#[test]
fn one_outcome_covers_every_draw_of_a_slot() -> TestResult {
    let target = target(640, 480)?;
    let request = clipped(3, rect(10.0, 10.0, 50.0, 50.0)?);
    let plan = resolve_clip(target, &[3], &[request])?;
    assert_eq!(plan.len(), 1);
    assert_eq!(plan.slot(0), Some(3));
    let first = plan.action_for_slot(0, 3, target)?;
    let second = plan.action_for_slot(0, 3, target)?;
    assert_eq!(first, second);
    assert_eq!(first, ScissorAction::Set(scissor(10, 430, 40, 40)?));
    Ok(())
}

#[test]
fn slot_alignment_is_validated() -> TestResult {
    let target = target(640, 480)?;
    assert_eq!(
        resolve_clip(target, &[0, 1], &[unclipped(0)]),
        Err(ClipError::SlotCountMismatch {
            ordered: 2,
            requests: 1
        })
    );
    assert_eq!(
        resolve_clip(target, &[0], &[unclipped(1)]),
        Err(ClipError::SlotMismatch {
            index: 0,
            expected: 0,
            actual: 1
        })
    );
    assert_eq!(
        resolve_clip(target, &[0, 0], &[unclipped(0), unclipped(0)]),
        Err(ClipError::DuplicateSlot { slot: 0 })
    );
    Ok(())
}

#[test]
fn unknown_draw_index_is_rejected() -> TestResult {
    let target = target(640, 480)?;
    let plan = one_slot(target, unclipped(0))?;
    assert_eq!(
        plan.action_for_slot(1, 0, target),
        Err(ClipError::UnknownSlotIndex { index: 1, len: 1 })
    );
    assert_eq!(plan.slot(1), None);
    assert_eq!(plan.outcome(1), None);
    Ok(())
}

#[test]
fn empty_frame_yields_an_empty_plan() -> TestResult {
    let plan = resolve_clip(target(640, 480)?, &[], &[])?;
    assert!(plan.is_empty());
    assert_eq!(plan.len(), 0);
    assert!(plan.outcomes().is_empty());
    Ok(())
}

#[test]
fn half_pixel_edges_follow_agg_rounding() -> TestResult {
    let plan = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, 10.0, 10.5, 100.0)?),
    )?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(10, 380, 1, 90)?))
    );
    let below_half = one_slot(
        target(640, 480)?,
        clipped(0, rect(10.0, 10.0, 10.4999, 100.0)?),
    )?;
    assert_eq!(below_half.outcome(0), Some(ClipOutcome::Empty));
    Ok(())
}

#[test]
fn subpixel_rect_rounds_each_edge_to_the_nearest_pixel() -> TestResult {
    let plan = one_slot(target(640, 480)?, clipped(0, rect(10.3, 10.3, 20.7, 20.7)?))?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(10, 459, 11, 11)?))
    );
    Ok(())
}

#[test]
fn one_pixel_rect_stays_one_pixel() -> TestResult {
    let plan = one_slot(target(640, 480)?, clipped(0, rect(10.0, 10.0, 11.0, 11.0)?))?;
    assert_eq!(
        plan.outcome(0),
        Some(ClipOutcome::Scissor(scissor(10, 469, 1, 1)?))
    );
    Ok(())
}

#[test]
fn resolve_is_deterministic_and_does_not_mutate_input() -> TestResult {
    let target = target(640, 480)?;
    let requests = vec![
        clipped(4, rect(5.0, 6.0, 305.0, 106.0)?),
        unclipped(9),
        clipped(2, rect(-5.0, 400.0, 700.0, 700.0)?),
    ];
    let slots = [4, 9, 2];
    let before = requests.clone();
    let first = resolve_clip(target, &slots, &requests)?;
    let second = resolve_clip(target, &slots, &requests)?;
    assert_eq!(requests, before);
    assert_eq!(first, second);
    assert_eq!(first.outcomes(), second.outcomes());
    Ok(())
}
