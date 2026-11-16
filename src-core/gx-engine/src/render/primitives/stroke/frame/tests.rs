use super::super::{
    LineEncodeStats, SlotEncode, SlotEncodeOutcome, check_plan_binding, check_plan_owner,
};
use super::*;
use crate::draw::clip::ClipTarget;
use crate::draw::frame::{FrameSlot, FrameTarget, plan_frame};
use crate::render::primitives::stroke::LineInstancing;
use std::sync::Arc;

fn target(width: u32, height: u32) -> LineTargetInfo {
    LineTargetInfo {
        width,
        height,
        sample_count: 4,
    }
}

fn instance(raw: u64) -> LineRendererInstance {
    LineRendererInstance::from_raw(raw)
}

#[test]
fn stale_generation_is_rejected() {
    let target = target(640, 480);
    assert!(matches!(
        check_plan_binding(instance(1), instance(1), 3, 4, target, target),
        Err(LineError::StaleFramePlan {
            prepared: 3,
            current: 4
        })
    ));
}

#[test]
fn target_change_is_rejected() {
    assert!(matches!(
        check_plan_binding(
            instance(1),
            instance(1),
            4,
            4,
            target(640, 480),
            target(800, 600)
        ),
        Err(LineError::PlanTargetMismatch { .. })
    ));
}

#[test]
fn matching_binding_is_accepted() {
    let target = target(640, 480);
    assert!(check_plan_binding(instance(1), instance(1), 4, 4, target, target).is_ok());
}

#[test]
fn foreign_instance_is_rejected_even_with_equal_generation_and_size() {
    let target = target(640, 480);
    assert!(matches!(
        check_plan_binding(instance(1), instance(2), 4, 4, target, target),
        Err(LineError::PlanInstanceMismatch { .. })
    ));
}

#[test]
fn owner_check_ignores_generation_and_target() {
    // Submission confirmation must accept an owned older plan; it only rejects
    // a plan prepared by another renderer instance.
    assert!(check_plan_owner(instance(1), instance(1)).is_ok());
    assert!(matches!(
        check_plan_owner(instance(1), instance(2)),
        Err(LineError::PlanInstanceMismatch { .. })
    ));
}

#[test]
fn instance_identity_survives_value_moves() {
    let original = instance(9);
    let moved = original;
    assert_eq!(original, moved);
    assert!(check_plan_binding(moved, original, 4, 4, target(1, 1), target(1, 1)).is_ok());
}

#[test]
fn allocated_instances_are_distinct() {
    let first = LineRendererInstance::allocate();
    let second = LineRendererInstance::allocate();
    assert_ne!(first, second);
}

#[test]
fn empty_clip_is_not_counted_as_a_draw() {
    let mut stats = LineEncodeStats::default();
    stats.record(SlotEncode {
        prepared: true,
        outcome: SlotEncodeOutcome::SkippedEmptyClip,
        scissor_set: false,
        line_draws: 0,
        curve_draws: 0,
        dash_draws: 0,
    });
    assert_eq!(stats.slots_prepared, 1);
    assert_eq!(stats.slots_prepared_skipped_empty_clip, 1);
    assert_eq!(stats.slots_skipped_empty_clip, 1);
    assert_eq!(stats.slots_drawn, 0);
    assert_eq!(stats.scissor_sets, 0);
    assert_eq!(stats.draws_emitted, 0);
    assert_eq!(stats.indirect_draws, 0);
}

#[test]
fn unprepared_visible_slot_sets_a_scissor_and_emits_nothing() {
    let mut stats = LineEncodeStats::default();
    stats.record(SlotEncode {
        prepared: false,
        outcome: SlotEncodeOutcome::Unprepared,
        scissor_set: true,
        line_draws: 0,
        curve_draws: 0,
        dash_draws: 0,
    });
    assert_eq!(stats.slots_unprepared, 1);
    assert_eq!(stats.scissor_sets, 1);
    assert_eq!(stats.draws_emitted, 0);
}

#[test]
fn encoded_slot_counts_draws_and_indirect_draws_separately() {
    let mut stats = LineEncodeStats {
        slots_total: 3,
        ..LineEncodeStats::default()
    };
    stats.record(SlotEncode {
        prepared: true,
        outcome: SlotEncodeOutcome::Encoded,
        scissor_set: true,
        line_draws: 4,
        curve_draws: 0,
        dash_draws: 0,
    });
    stats.record(SlotEncode {
        prepared: true,
        outcome: SlotEncodeOutcome::Encoded,
        scissor_set: true,
        line_draws: 0,
        curve_draws: 3,
        dash_draws: 0,
    });
    stats.record(SlotEncode {
        prepared: true,
        outcome: SlotEncodeOutcome::Encoded,
        scissor_set: true,
        line_draws: 0,
        curve_draws: 0,
        dash_draws: 1,
    });
    assert_eq!(stats.slots_drawn, 3);
    assert_eq!(stats.scissor_sets, 3);
    assert_eq!(stats.line_draws, 4);
    assert_eq!(stats.curve_draws, 3);
    assert_eq!(stats.dash_draws, 1);
    assert_eq!(stats.indirect_draws, 4);
    assert_eq!(stats.draws_emitted, 8);
}

fn three_slot_plan() -> LineFramePlan {
    let clip_target = match ClipTarget::new(640, 480) {
        Ok(clip_target) => clip_target,
        Err(error) => panic!("clip target rejected: {error}"),
    };
    let slots = [
        FrameSlot {
            slot: 0,
            target: FrameTarget::Line(0),
            zorder: 1.0,
            insertion_index: 0,
            clip: None,
        },
        FrameSlot {
            slot: 1,
            target: FrameTarget::Line(1),
            zorder: 2.0,
            insertion_index: 1,
            clip: None,
        },
        FrameSlot {
            slot: 2,
            target: FrameTarget::Path(0),
            zorder: 3.0,
            insertion_index: 2,
            clip: None,
        },
    ];
    let frame = match plan_frame(clip_target, 2, 1, &slots) {
        Ok(frame) => frame,
        Err(error) => panic!("frame rejected: {error}"),
    };
    LineFramePlan::new(
        instance(1),
        1,
        target(640, 480),
        FrameAlphaMode::Opaque,
        Arc::new(frame),
        LineInstancing::Off,
    )
}

#[test]
fn unprepared_slots_report_no_kind_or_draws() {
    let plan = three_slot_plan();
    assert_eq!(plan.slot_kind(0), None);
    assert_eq!(plan.slot_planned_draws(0), None);
    assert!(!plan.has_dash());
}

#[test]
fn prepared_slots_report_the_geometry_the_ordered_route_schedules() {
    let mut plan = three_slot_plan();
    plan.prepared[0] = Some(DrawTarget::Line(0));
    plan.items.push(PlannedLine {
        run_id_bytes: 0,
        id: crate::model::LineId::new(1),
        runs: vec![0..2, 2..4],
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        arc_segments: 0,
        dash: false,
        planned_draws: 4,
        #[cfg(feature = "experimental-depth")]
        instanced: None,
        #[cfg(feature = "experimental-depth")]
        batch: None,
    });
    plan.prepared[1] = Some(DrawTarget::Line(1));
    plan.items.push(PlannedLine {
        run_id_bytes: 0,
        id: crate::model::LineId::new(2),
        runs: vec![0..2, 2..4],
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        arc_segments: 0,
        dash: true,
        planned_draws: 1,
        #[cfg(feature = "experimental-depth")]
        instanced: None,
        #[cfg(feature = "experimental-depth")]
        batch: None,
    });
    plan.prepared[2] = Some(DrawTarget::Curve(0));
    plan.curves.push(PlannedCurve {
        id: crate::model::PathId::new(1),
        cap: LineCap::Round,
        join: LineJoin::Round,
        cap_count: 2,
        planned_draws: 3,
        expansion_pending: false,
    });

    assert_eq!(plan.slot_kind(0), Some(LineSlotKind::Line));
    assert_eq!(plan.slot_kind(1), Some(LineSlotKind::Dash));
    assert_eq!(plan.slot_kind(2), Some(LineSlotKind::Curve));
    assert_eq!(plan.slot_planned_draws(0), Some(4));
    assert_eq!(plan.slot_planned_draws(1), Some(1));
    assert_eq!(plan.slot_planned_draws(2), Some(3));
    assert!(plan.has_dash());
}

#[test]
fn slot_and_draw_counts_cover_both_kinds() {
    let clip_target = match ClipTarget::new(640, 480) {
        Ok(clip_target) => clip_target,
        Err(error) => panic!("clip target rejected: {error}"),
    };
    let slots = [
        FrameSlot {
            slot: 0,
            target: FrameTarget::Line(0),
            zorder: 1.0,
            insertion_index: 0,
            clip: None,
        },
        FrameSlot {
            slot: 1,
            target: FrameTarget::Path(0),
            zorder: 2.0,
            insertion_index: 1,
            clip: None,
        },
    ];
    let frame = match plan_frame(clip_target, 1, 1, &slots) {
        Ok(frame) => frame,
        Err(error) => panic!("frame rejected: {error}"),
    };
    let plan = LineFramePlan::new(
        instance(1),
        1,
        target(640, 480),
        FrameAlphaMode::Opaque,
        Arc::new(frame),
        LineInstancing::Off,
    );
    assert_eq!(plan.slot_count(), 2);
    assert_eq!(plan.draw_count(), 0);
    assert!(plan.is_empty());
}
