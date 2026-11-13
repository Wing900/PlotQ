//! Typed-error probes for a logical-only scene.
//!
//! These probes use the pure draw modules only: no device, no target texture,
//! no readback. They exist because the official Agg entry has no equivalent
//! input for a rejected frame or a stale plan, so the rejection is recorded
//! here instead of being turned into a fake image comparison.

use matplotlib_gx_core::draw::clip::{
    ClipError, ClipOutcome, ClipRect, ClipRequest, ClipTarget, resolve_clip,
};
use matplotlib_gx_core::draw::frame::{FrameError, FramePlan, FrameSlot, FrameTarget, plan_frame};
use serde_json::json;

use crate::scene::{LogicalCase, Result, Scene, error};

/// Run every logical case of one scene and return its record.
///
/// # Errors
///
/// Returns an error when a probe is unknown or when the product value differs
/// from the value the scene file declares.
pub(crate) fn run_logical(scene: &Scene) -> Result<serde_json::Value> {
    let mut cases = Vec::with_capacity(scene.logical_cases.len());
    for case in &scene.logical_cases {
        cases.push(run_case(case)?);
    }
    let unavailable = scene
        .not_available
        .iter()
        .map(|entry| {
            json!({
                "name": entry.name,
                "reason": entry.reason,
                "locating": entry.locating,
                "status": "PRODUCT_GAP_REPORTED",
                "evidence": "recorded from the scene file; no product behaviour is claimed",
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "scene": scene.name,
        "requirement": scene.requirement,
        "purpose": scene.purpose,
        "image": false,
        "status": "UNRUN",
        "cases": cases,
        "not_available": unavailable,
        "note": "No image exists for this scene. A logical probe result is a typed rejection, not a pixel result.",
    }))
}

fn run_case(case: &LogicalCase) -> Result<serde_json::Value> {
    let observed = probe(&case.probe)?;
    let mut record = json!({
        "name": case.name,
        "probe": case.probe,
        "call": case.call,
        "expect": case.expect,
    });
    match &observed {
        Observed::Error { variant, debug } => {
            let expected = case.expect_variant.as_deref().ok_or_else(|| {
                error(format!(
                    "{}: probe returned an error but the scene declares no expect_variant",
                    case.name
                ))
            })?;
            if expected != variant {
                return Err(error(format!(
                    "{}: product returned {debug}, declared {expected}",
                    case.name
                )));
            }
            record["actual_variant"] = json!(variant);
            record["actual_debug"] = json!(debug);
            record["matched"] = json!(true);
        }
        Observed::Value(value) => {
            let expected = case.expect_value.as_deref().ok_or_else(|| {
                error(format!(
                    "{}: probe returned a value but the scene declares no expect_value",
                    case.name
                ))
            })?;
            if expected != value {
                return Err(error(format!(
                    "{}: product returned {value}, declared {expected}",
                    case.name
                )));
            }
            record["actual_value"] = json!(value);
            record["matched"] = json!(true);
        }
    }
    Ok(record)
}

enum Observed {
    Error { variant: String, debug: String },
    Value(String),
}

fn probe(name: &str) -> Result<Observed> {
    match name {
        "resized_target" => {
            let plan = two_slot_plan(0.0, 1.0)?;
            let wider = clip_target(1280, 960)?;
            match plan.clips().action(0, wider) {
                Ok(action) => Err(error(format!(
                    "resized_target: expected a rejection, got {action:?}"
                ))),
                Err(cause) => Ok(clip_error(&cause)),
            }
        }
        "same_size_reordered_slots" => {
            let plan = two_slot_plan(0.0, 1.0)?;
            let target = clip_target(640, 480)?;
            match plan.clips().action_for_slot(0, 1, target) {
                Ok(action) => Err(error(format!(
                    "same_size_reordered_slots: expected a rejection, got {action:?}"
                ))),
                Err(cause) => Ok(clip_error(&cause)),
            }
        }
        "foreign_plan_same_size" => {
            // The second plan orders slots [1, 0]. Query it with slot 0 from
            // the first plan's position 0. This checks slot association only;
            // renderer-instance rejection needs the real renderer API.
            let _first = two_slot_plan(0.0, 1.0)?;
            let second = two_slot_plan(5.0, -5.0)?;
            let target = clip_target(640, 480)?;
            match second.clips().action_for_slot(0, 0, target) {
                Ok(action) => Err(error(format!(
                    "foreign_plan_same_size: expected a rejection, got {action:?}"
                ))),
                Err(cause) => Ok(clip_error(&cause)),
            }
        }
        "duplicate_line_target" => {
            let slots = [
                frame_slot(0, FrameTarget::Line(0), 0.0),
                frame_slot(1, FrameTarget::Line(0), 1.0),
            ];
            match plan_frame(clip_target(640, 480)?, 2, 0, &slots) {
                Ok(_) => Err(error("duplicate_line_target: expected a rejection")),
                Err(cause) => Ok(frame_error(&cause)),
            }
        }
        "missing_slot_metadata" => {
            let slots = [frame_slot(0, FrameTarget::Path(0), 0.0)];
            match plan_frame(clip_target(640, 480)?, 0, 2, &slots) {
                Ok(_) => Err(error("missing_slot_metadata: expected a rejection")),
                Err(cause) => Ok(frame_error(&cause)),
            }
        }
        "non_finite_clip_edge" => match ClipRect::from_display_pixels(f64::NAN, 0.0, 10.0, 10.0) {
            Ok(_) => Err(error("non_finite_clip_edge: expected a rejection")),
            Err(cause) => Ok(clip_error(&cause)),
        },
        "all_zero_rect_outcome" => single_outcome(320, 240, Some((0.0, 0.0, 0.0, 0.0))),
        "null_clip_outcome" => single_outcome(320, 240, None),
        "half_edge_rounds_up" => single_outcome(640, 480, Some((20.0, 10.0, 20.5, 100.0))),
        "reversed_bounds_normalise" => single_outcome(640, 480, Some((100.0, 100.0, 60.0, 60.0))),
        other => Err(error(format!("unknown logical probe {other}"))),
    }
}

fn single_outcome(width: u32, height: u32, rect: Option<(f64, f64, f64, f64)>) -> Result<Observed> {
    let target = clip_target(width, height)?;
    let request = match rect {
        Some((x0, y0, x1, y1)) => ClipRequest {
            slot: 0,
            rect: Some(ClipRect::from_display_pixels(x0, y0, x1, y1)?),
        },
        None => ClipRequest {
            slot: 0,
            rect: None,
        },
    };
    let plan = resolve_clip(target, &[0], &[request])?;
    let outcome = *plan
        .outcomes()
        .first()
        .ok_or_else(|| error("single_outcome: clip plan is empty"))?;
    Ok(Observed::Value(match outcome {
        ClipOutcome::Unclipped => "Unclipped".into(),
        ClipOutcome::Empty => "Empty".into(),
        ClipOutcome::Scissor(rect) => format!(
            "Scissor {},{},{},{}",
            rect.x(),
            rect.y(),
            rect.width(),
            rect.height()
        ),
    }))
}

fn clip_target(width: u32, height: u32) -> Result<ClipTarget> {
    Ok(ClipTarget::new(width, height)?)
}

fn frame_slot(slot: u32, target: FrameTarget, zorder: f64) -> FrameSlot {
    FrameSlot {
        slot,
        target,
        zorder,
        insertion_index: u64::from(slot),
        clip: None,
    }
}

fn two_slot_plan(first: f64, second: f64) -> Result<FramePlan> {
    let slots = [
        frame_slot(0, FrameTarget::Line(0), first),
        frame_slot(1, FrameTarget::Line(1), second),
    ];
    Ok(plan_frame(clip_target(640, 480)?, 2, 0, &slots)?)
}

fn clip_error(cause: &ClipError) -> Observed {
    let variant = match cause {
        ClipError::NonFiniteEdge { .. } => "NonFiniteEdge",
        ClipError::InvalidTarget { .. } => "InvalidTarget",
        ClipError::DuplicateSlot { .. } => "DuplicateSlot",
        ClipError::SlotCountMismatch { .. } => "SlotCountMismatch",
        ClipError::SlotMismatch { .. } => "SlotMismatch",
        ClipError::UnknownSlotIndex { .. } => "UnknownSlotIndex",
        ClipError::StaleSlot { .. } => "StaleSlot",
        ClipError::TargetMismatch { .. } => "TargetMismatch",
        ClipError::InvalidScissor { .. } => "InvalidScissor",
    };
    Observed::Error {
        variant: variant.into(),
        debug: format!("{cause:?}"),
    }
}

fn frame_error(cause: &FrameError) -> Observed {
    let variant = match cause {
        FrameError::SlotCountOverflow { .. } => "SlotCountOverflow",
        FrameError::SlotCountMismatch { .. } => "SlotCountMismatch",
        FrameError::SlotOutOfRange { .. } => "SlotOutOfRange",
        FrameError::DuplicateSlot { .. } => "DuplicateSlot",
        FrameError::MissingSlot { .. } => "MissingSlot",
        FrameError::LineIndexOutOfRange { .. } => "LineIndexOutOfRange",
        FrameError::PathIndexOutOfRange { .. } => "PathIndexOutOfRange",
        FrameError::DuplicateLineTarget { .. } => "DuplicateLineTarget",
        FrameError::DuplicatePathTarget { .. } => "DuplicatePathTarget",
        FrameError::MissingLineTarget { .. } => "MissingLineTarget",
        FrameError::MissingPathTarget { .. } => "MissingPathTarget",
        FrameError::Order(_) => "Order",
        FrameError::Clip(_) => "Clip",
    };
    Observed::Error {
        variant: variant.into(),
        debug: format!("{cause:?}"),
    }
}
