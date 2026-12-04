//! Acceptance boundary specifications; execution requires explicit authorization.

use plotq_acceptance::resource_exec::ExecutionStatus;
use plotq_acceptance::{
    ENDPOINT_READBACK, ENDPOINT_RENDER_COMPLETION, ExecutionFlags, Gate, GateOutcome, Standard,
    Status, aggregate, workspace_path,
};
use std::collections::HashSet;

fn gate(status: Status, required: bool) -> GateOutcome {
    GateOutcome {
        id: "gate".into(),
        required,
        status,
        details: vec![],
    }
}

#[test]
fn required_fail_dominates_pending_review_and_missing_evidence() -> plotq_acceptance::Result<()> {
    assert_eq!(
        aggregate(&[
            gate(Status::NotRun, true),
            gate(Status::ReviewRequired, true),
            gate(Status::Fail, true)
        ])?,
        Status::Fail
    );
    Ok(())
}

#[test]
fn review_and_missing_evidence_cannot_aggregate_to_pass() -> plotq_acceptance::Result<()> {
    assert_eq!(
        aggregate(&[
            gate(Status::Pass, true),
            gate(Status::ReviewRequired, true),
            gate(Status::NotRun, true)
        ])?,
        Status::ReviewRequired
    );
    assert_eq!(
        aggregate(&[gate(Status::Pass, true), gate(Status::NotRun, true)])?,
        Status::NotRun
    );
    assert_eq!(
        aggregate(&[gate(Status::Unsupported, true)])?,
        Status::Unsupported
    );
    Ok(())
}

#[test]
fn empty_required_set_is_configuration_error() {
    assert!(aggregate(&[]).is_err());
    assert!(aggregate(&[gate(Status::Pass, false)]).is_err());
}

#[test]
fn optional_unimplemented_gate_does_not_redefine_explicit_scope() -> plotq_acceptance::Result<()> {
    assert_eq!(
        aggregate(&[gate(Status::Pass, true), gate(Status::Unsupported, false)])?,
        Status::Pass
    );
    Ok(())
}

#[test]
fn default_execution_does_not_authorize_tests_images_or_benchmarks() {
    let flags = ExecutionFlags::default();
    assert!(!flags.tests && !flags.images && !flags.benchmarks);
}

#[test]
fn unknown_standard_fields_and_unknown_gate_are_rejected() -> plotq_acceptance::Result<()> {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../acceptance/standards/engineering-v1.json"
    ))?;
    value["shell_command"] = serde_json::json!("run anything");
    assert!(serde_json::from_value::<Standard>(value).is_err());
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../acceptance/standards/engineering-v1.json"
    ))?;
    value["required_gates"] = serde_json::json!(["looks-good"]);
    assert!(serde_json::from_value::<Standard>(value).is_err());
    Ok(())
}

#[test]
fn empty_image_cases_and_duplicate_gates_are_invalid() -> plotq_acceptance::Result<()> {
    let mut standard: Standard = serde_json::from_str(include_str!(
        "../../acceptance/standards/engineering-v1.json"
    ))?;
    standard.required_gates = vec![Gate::Engineering, Gate::Engineering];
    assert!(standard.validate().is_err());
    standard.required_gates = vec![Gate::Image];
    assert!(standard.validate().is_err());
    Ok(())
}

#[test]
fn traversal_and_absolute_fixture_paths_are_rejected() {
    assert!(workspace_path(std::path::Path::new("."), "../outside").is_err());
    assert!(workspace_path(std::path::Path::new("."), "/outside").is_err());
    assert!(workspace_path(std::path::Path::new("."), "tests/fixtures/stroke-v1").is_ok());
}

#[test]
fn gpu_line_profile_freezes_scope_without_self_approving() -> plotq_acceptance::Result<()> {
    let standard: Standard =
        serde_json::from_str(include_str!("../../acceptance/standards/gpu-line-v1.json"))?;
    standard.validate()?;
    assert_eq!(standard.cases.len(), 23);
    assert_eq!(standard.performance.workloads.len(), 6);
    assert!(standard.baseline_manifest.is_none());
    assert!(!standard.thresholds_calibrated);
    assert!(standard.performance.min_speedup.is_none());
    assert_eq!(standard.required_gates.len(), 5);
    Ok(())
}

fn roi_contains(bounds: [u32; 4], point: [u32; 2]) -> bool {
    point[0] >= bounds[0] && point[0] < bounds[2] && point[1] >= bounds[1] && point[1] < bounds[3]
}

#[test]
fn gpu_line_rois_cover_join_tips_and_precision_path() -> plotq_acceptance::Result<()> {
    let standard: Standard =
        serde_json::from_str(include_str!("../../acceptance/standards/gpu-line-v1.json"))?;
    for (case_id, roi_name) in [
        ("miter-limited-bevel-frame-0", "limited-join"),
        ("sharp-miter-frame-0", "sharp-join"),
    ] {
        let Some(case) = standard.cases.iter().find(|case| case.id == case_id) else {
            panic!("frozen join case: {case_id}");
        };
        let Some(roi) = case.rois.iter().find(|roi| roi.name == roi_name) else {
            panic!("frozen join ROI: {roi_name}");
        };
        // Official Agg tip and PlotQ miter-limited bevel tip both lie on y=240.
        assert!(
            roi_contains(roi.bounds, [392, 240]),
            "{case_id} reference tip"
        );
        assert!(roi_contains(roi.bounds, [384, 240]), "{case_id} bevel tip");
    }

    let Some(large_offset) = standard
        .cases
        .iter()
        .find(|case| case.id == "large-offset-frame-0")
    else {
        panic!("frozen precision case");
    };
    let roi = &large_offset.rois[0];
    // The first full run used y>=104 and missed the peak and right segment.
    assert_eq!(roi.bounds[1], 0);
    for point in [[78, 181], [300, 0], [560, 60]] {
        assert!(
            roi_contains(roi.bounds, point),
            "precision path point {point:?}"
        );
    }
    Ok(())
}

#[test]
fn gpu_line_v2_declares_render_completion_without_readback() -> plotq_acceptance::Result<()> {
    let standard: Standard =
        serde_json::from_str(include_str!("../../acceptance/standards/gpu-line-v2.json"))?;
    standard.validate()?;
    assert_eq!(standard.id, "gpu-line-v2");
    assert_eq!(standard.performance.endpoint, ENDPOINT_RENDER_COMPLETION);
    assert_eq!(standard.cases.len(), 23);
    assert_eq!(standard.performance.workloads.len(), 6);

    let mut invalid: Standard =
        serde_json::from_str(include_str!("../../acceptance/standards/gpu-line-v2.json"))?;
    invalid.performance.endpoint = ENDPOINT_READBACK.into();
    assert!(invalid.validate().is_err());
    Ok(())
}

#[test]
fn calibrated_image_profile_requires_every_numeric_limit() -> plotq_acceptance::Result<()> {
    let value: serde_json::Value = serde_json::from_str(include_str!(
        "../../acceptance/standards/gpu-line-close-v1.json"
    ))?;
    serde_json::from_value::<Standard>(value.clone())?.validate()?;
    for field in [
        "max_rgb_mae",
        "max_rgb_rmse",
        "max_changed_pixel_fraction",
        "max_bbox_edge_difference_px",
        "min_ssim",
    ] {
        let mut incomplete = value.clone();
        incomplete["image_thresholds"][field] = serde_json::Value::Null;
        let standard: Standard = serde_json::from_value(incomplete.clone())?;
        assert!(standard.validate().is_err(), "accepted absent {field}");
        // Pending calibration remains a valid configuration, never an image PASS.
        incomplete["thresholds_calibrated"] = serde_json::json!(false);
        serde_json::from_value::<Standard>(incomplete)?.validate()?;
    }
    Ok(())
}

fn resource_value() -> plotq_acceptance::Result<serde_json::Value> {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../acceptance/standards/engineering-v1.json"
    ))?;
    value["resources"] = serde_json::json!({
        "spec": "experiments/2026-11-12-c03-resources/specs/gpu-line-resources-v2.json",
        "result": "resource-result.json",
        "envelope": "resource-envelope.json",
        "probe": {
            "spec_sha256": "a".repeat(64),
            "path_count": 4,
            "rounds": 6
        },
        "budget": {
            "max_peak_rss_bytes": null,
            "max_churn_growth_bytes": null
        },
        "timeout_seconds": 300
    });
    Ok(value)
}

#[test]
fn resource_execution_is_opt_in_with_distinct_failure_codes() {
    assert_eq!(
        ExecutionStatus::NotAuthorized.acceptance_status(),
        Some(Status::NotRun)
    );
    assert_eq!(ExecutionStatus::NotAuthorized.exit_code(), 3);
    let mut codes = HashSet::new();
    for status in [
        ExecutionStatus::TimedOut,
        ExecutionStatus::Failed,
        ExecutionStatus::MissingResult,
        ExecutionStatus::Stale,
        ExecutionStatus::Tampered,
    ] {
        assert!(codes.insert(status.exit_code()), "duplicate exit code");
    }
    assert_eq!(ExecutionStatus::TimedOut.exit_code(), 5);
    assert_eq!(ExecutionStatus::Failed.exit_code(), 1);
    assert_eq!(ExecutionStatus::MissingResult.exit_code(), 6);
    assert_eq!(ExecutionStatus::Stale.exit_code(), 7);
    assert_eq!(ExecutionStatus::Tampered.exit_code(), 8);
    assert_eq!(
        ExecutionStatus::MissingResult.acceptance_status(),
        Some(Status::NotRun)
    );
    assert_eq!(
        ExecutionStatus::Tampered.acceptance_status(),
        Some(Status::Fail)
    );
    assert_eq!(ExecutionStatus::Executed.acceptance_status(), None);
}

#[test]
fn resource_standard_rejects_shell_commands_and_outside_specs() -> plotq_acceptance::Result<()> {
    let mut value = resource_value()?;
    value["resources"]["command"] = serde_json::json!("run anything");
    assert!(serde_json::from_value::<Standard>(value.clone()).is_err());
    let mut value = resource_value()?;
    value["resources"]["spec"] = serde_json::json!("tests/fixtures/arbitrary.json");
    let standard: Standard = serde_json::from_value(value)?;
    assert!(standard.validate().is_err());
    let mut value = resource_value()?;
    value["resources"]["timeout_seconds"] = serde_json::json!(0);
    let standard: Standard = serde_json::from_value(value)?;
    assert!(standard.validate().is_err());
    let standard: Standard = serde_json::from_value(resource_value()?)?;
    standard.validate()?;
    Ok(())
}
