//! Independent re-derivation tests for the C03 resource gate.
//!
//! The gate module is included by path so this test compiles the exact text that
//! the acceptance adapter will use. Nothing here starts a GPU or reads pixels.

#[path = "../../tools/gx-acceptance/src/resources/mod.rs"]
mod resources;

use resources::{
    Envelope, FrozenProbe, ProbeResult, ProbeSpec, ResourceBudget, Verdict, assess, validate_spec,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::error::Error;

const SPEC: &str = include_str!(
    "../../experiments/2026-11-12-c03-resources/specs/gpu-line-close-resources-v1.json"
);

fn phase(id: &str, resident: u32, buffers: u32, upload: u64, expansions: u32) -> Value {
    json!({
        "id": id,
        "resident_paths": resident,
        "buffer_creations": buffers,
        "draw_calls": u32::from(buffers > 0),
        "curve_count": if id == "cold" { 5 } else { 0 },
        "curve_command_count": if id == "cold" { 20 } else { 0 },
        "curve_point_capacity": if id == "cold" { 256 } else { 0 },
        "curve_run_count": if id == "cold" { 5 } else { 0 },
        "curve_command_upload_bytes": upload,
        "curve_bound_upload_bytes": 0,
        "curve_cap_upload_bytes": 0,
        "curve_expansions": expansions,
        "curve_scanned_commands": 0,
        "point_upload_bytes": 0,
        "run_id_upload_bytes": 0,
        "uniform_upload_bytes": 0
    })
}

fn result_value() -> Value {
    json!({
        "schema_version": 1,
        "spec_sha256": format!("{:x}", Sha256::digest(SPEC.as_bytes())),
        "identity": {
            "adapter": "test",
            "backend": "test",
            "device_type": "IntegratedGpu",
            "driver": "test",
            "format": "Rgba8UnormSrgb",
            "sample_count": 4,
            "release": true
        },
        "path_count": 5,
        "rounds": 6,
        "phases": [
            phase("cold", 5, 1, 400, 1),
            phase("steady_redraw", 5, 0, 0, 0),
            phase("update", 5, 0, 800, 5),
            phase("empty_after_release", 0, 0, 0, 0),
            phase("rebuild_after_release", 5, 1, 400, 1)
        ],
        "release": [null, null, null, null, null],
        "churn": {
            "creations_per_round": [1, 1, 1, 1, 1, 1],
            "resident_after_clear": [0, 0, 0, 0, 0, 0],
            "working_set_before_bytes": 1000,
            "working_set_after_bytes": 1000,
            "working_set_growth_bytes": 0,
            "peak_rss_bytes": 1000
        }
    })
}

fn result() -> Result<ProbeResult, Box<dyn Error>> {
    Ok(serde_json::from_value(result_value())?)
}

fn assess_value(value: Value) -> Result<Verdict, Box<dyn Error>> {
    let standard = "a".repeat(64);
    let source = "c".repeat(64);
    let envelope = envelope(&standard, &source)?;
    let result: ProbeResult = serde_json::from_value(value)?;
    let spec = healthy_spec()?;
    Ok(assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard,
        &source,
    )
    .0)
}

#[test]
fn multiple_commands_and_one_expansion_per_updated_path_are_accepted() -> Result<(), Box<dyn Error>>
{
    assert_eq!(assess_value(result_value())?, Verdict::ReviewRequired);
    let mut wrong = result_value();
    wrong["phases"][2]["curve_expansions"] = json!(1);
    assert_eq!(assess_value(wrong)?, Verdict::Fail);
    Ok(())
}

#[test]
fn truncated_churn_and_non_hardware_identity_fail_closed() -> Result<(), Box<dyn Error>> {
    for field in ["creations_per_round", "resident_after_clear"] {
        let mut wrong = result_value();
        wrong["churn"][field] = json!([]);
        assert_eq!(
            assess_value(wrong)?,
            Verdict::Fail,
            "accepted empty {field}"
        );
    }
    let mut wrong = result_value();
    wrong["identity"]["device_type"] = json!("Cpu");
    assert_eq!(assess_value(wrong)?, Verdict::Fail);
    Ok(())
}

fn frozen() -> FrozenProbe {
    FrozenProbe {
        spec_sha256: format!("{:x}", Sha256::digest(SPEC.as_bytes())),
        path_count: 5,
        rounds: 6,
    }
}

fn envelope(standard: &str, source: &str) -> Result<Envelope, Box<dyn Error>> {
    Ok(serde_json::from_value(json!({
        "schema_version": 1,
        "standard_sha256": standard,
        "source_sha256": source,
        "spec_sha256": format!("{:x}", Sha256::digest(SPEC.as_bytes())),
        "result_sha256": "b".repeat(64)
    }))?)
}

fn healthy_spec() -> Result<ProbeSpec, Box<dyn Error>> {
    Ok(serde_json::from_str(SPEC)?)
}

#[test]
fn verdict_ids_are_stable() {
    assert_eq!(Verdict::Pass.id(), "PASS");
    assert_eq!(Verdict::Fail.id(), "FAIL");
    assert_eq!(Verdict::ReviewRequired.id(), "REVIEW_REQUIRED");
    assert_eq!(Verdict::NotRun.id(), "NOT_RUN");
}

#[test]
fn healthy_evidence_waits_for_both_budgets() -> Result<(), Box<dyn Error>> {
    let standard = "a".repeat(64);
    let source = "c".repeat(64);
    let envelope = envelope(&standard, &source)?;
    let result = result()?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard,
        &source,
    );
    assert_eq!(verdict, Verdict::ReviewRequired);
    assert!(details.iter().any(|detail| detail.contains("pending")));
    Ok(())
}

#[test]
fn cold_phase_that_allocates_nothing_fails() -> Result<(), Box<dyn Error>> {
    let standard = "a".repeat(64);
    let source = "c".repeat(64);
    let envelope = envelope(&standard, &source)?;
    let mut value = result_value();
    value["phases"][0]["buffer_creations"] = json!(0);
    let result: ProbeResult = serde_json::from_value(value)?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard,
        &source,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("cold_allocates"))
    );
    Ok(())
}

#[test]
fn a_readable_status_after_release_fails() -> Result<(), Box<dyn Error>> {
    let standard = "a".repeat(64);
    let source = "c".repeat(64);
    let envelope = envelope(&standard, &source)?;
    let mut value = result_value();
    value["release"][0] = json!("resident");
    value["phases"][3]["resident_paths"] = json!(1);
    let result: ProbeResult = serde_json::from_value(value)?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard,
        &source,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("release_returns_to_zero"))
    );
    Ok(())
}

#[test]
fn an_exceeded_peak_budget_fails() -> Result<(), Box<dyn Error>> {
    let standard = "a".repeat(64);
    let source = "c".repeat(64);
    let envelope = envelope(&standard, &source)?;
    let result = result()?;
    let spec = healthy_spec()?;
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(999),
        max_churn_growth_bytes: Some(0),
    };
    let (verdict, details) = assess(
        &frozen(),
        budget,
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard,
        &source,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("peak_rss_budget"))
    );
    Ok(())
}

#[test]
fn a_swapped_result_hash_fails() -> Result<(), Box<dyn Error>> {
    let standard = "a".repeat(64);
    let source = "c".repeat(64);
    let envelope = envelope(&standard, &source)?;
    let result = result()?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &"d".repeat(64),
        Some(&result),
        &standard,
        &source,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|detail| detail.contains("hash")));
    Ok(())
}

#[test]
fn evidence_for_another_source_is_not_run() -> Result<(), Box<dyn Error>> {
    let standard = "a".repeat(64);
    let envelope = envelope(&standard, &"b".repeat(64))?;
    let result = result()?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard,
        &"c".repeat(64),
    );
    assert_eq!(verdict, Verdict::NotRun);
    assert!(details.iter().any(|detail| detail.contains("different")));
    Ok(())
}

#[test]
fn a_cubic_with_two_points_is_rejected_before_execution() -> Result<(), Box<dyn Error>> {
    let mut value: Value = serde_json::from_str(SPEC)?;
    value["paths"][0]["commands"] = json!([
        {"code": "move", "points": [[1.0, 1.0]]},
        {"code": "curve", "points": [[2.0, 2.0], [3.0, 3.0]]}
    ]);
    value["paths_alt"][0]["commands"] = value["paths"][0]["commands"].clone();
    let spec: ProbeSpec = serde_json::from_value(value)?;
    assert!(validate_spec(&spec).is_err());
    Ok(())
}
