//! Independent re-derivation tests for the C03 resource gate.
//!
//! The gate module is included by path so this test compiles the exact text that
//! the acceptance adapter will use. Nothing here starts a GPU or reads pixels.

#[path = "../../tools/plotq-acceptance/src/resources/mod.rs"]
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
const SPEC_V2: &str =
    include_str!("../../experiments/2026-11-12-c03-resources/specs/gpu-line-resources-v2.json");

fn spec_sha() -> String {
    format!("{:x}", Sha256::digest(SPEC.as_bytes()))
}

fn standard() -> String {
    "a".repeat(64)
}

fn source() -> String {
    "c".repeat(64)
}

fn lock() -> String {
    "e".repeat(64)
}

fn program() -> String {
    "d".repeat(64)
}

fn phase(id: &str, resident: u32, buffers: u32, draws: u32, upload: u64, expansions: u32) -> Value {
    json!({
        "id": id,
        "resident_paths": resident,
        "buffer_creations": buffers,
        "draw_calls": draws,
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
        "spec_sha256": spec_sha(),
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
            phase("cold", 5, 1, 1, 400, 1),
            phase("steady_redraw", 5, 0, 5, 0, 0),
            phase("update", 5, 0, 5, 800, 5),
            phase("empty_after_release", 0, 0, 0, 0, 0),
            phase("rebuild_after_release", 5, 1, 1, 400, 1)
        ],
        "release": [null, null, null, null, null],
        "churn": {
            "creations_per_round": [1, 1, 1, 1, 1, 1],
            "resident_after_clear": [0, 0, 0, 0, 0, 0],
            "working_set_before_bytes": 1000,
            "working_set_after_bytes": 1000,
            "working_set_growth_bytes": 0,
            "peak_rss_bytes": 1000
        },
        "provenance": provenance(),
        "scenarios": []
    })
}

fn provenance() -> Value {
    json!({
        "standard_sha256": standard(),
        "source_sha256": source(),
        "spec_sha256": spec_sha(),
        "lock_sha256": lock(),
        "program_sha256": program(),
        "produced_unix_seconds": 1
    })
}

fn result() -> Result<ProbeResult, Box<dyn Error>> {
    Ok(serde_json::from_value(result_value())?)
}

fn envelope() -> Result<Envelope, Box<dyn Error>> {
    Ok(serde_json::from_value(json!({
        "schema_version": 1,
        "standard_sha256": standard(),
        "source_sha256": source(),
        "spec_sha256": spec_sha(),
        "result_sha256": "b".repeat(64),
        "program_sha256": program(),
        "lock_sha256": lock(),
        "produced_unix_seconds": 1
    }))?)
}

fn frozen() -> FrozenProbe {
    FrozenProbe {
        spec_sha256: spec_sha(),
        path_count: 5,
        rounds: 6,
    }
}

fn assess_value(value: Value) -> Result<Verdict, Box<dyn Error>> {
    assess_with(value, ResourceBudget::default(), &standard(), &source())
}

fn assess_with(
    value: Value,
    budget: ResourceBudget,
    standard: &str,
    source: &str,
) -> Result<Verdict, Box<dyn Error>> {
    Ok(assess_with_details(value, budget, standard, source)?.0)
}

fn assess_with_details(
    value: Value,
    budget: ResourceBudget,
    standard: &str,
    source: &str,
) -> Result<(Verdict, Vec<String>), Box<dyn Error>> {
    let envelope = envelope()?;
    let result: ProbeResult = serde_json::from_value(value)?;
    let spec = healthy_spec()?;
    Ok(assess(
        &frozen(),
        budget,
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        standard,
        source,
        &lock(),
    ))
}

fn assert_verdict(value: Value, expected: Verdict) -> Result<(), Box<dyn Error>> {
    let (verdict, details) =
        assess_with_details(value, ResourceBudget::default(), &standard(), &source())?;
    assert_eq!(verdict, expected, "details: {details:?}");
    Ok(())
}

#[test]
fn multiple_commands_and_one_expansion_per_updated_path_are_accepted() -> Result<(), Box<dyn Error>>
{
    assert_verdict(result_value(), Verdict::ReviewRequired)?;
    let mut wrong = result_value();
    wrong["phases"][2]["curve_expansions"] = json!(1);
    assert_verdict(wrong, Verdict::Fail)?;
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

#[test]
fn verdict_ids_are_stable() {
    assert_eq!(Verdict::Pass.id(), "PASS");
    assert_eq!(Verdict::Fail.id(), "FAIL");
    assert_eq!(Verdict::ReviewRequired.id(), "REVIEW_REQUIRED");
    assert_eq!(Verdict::NotRun.id(), "NOT_RUN");
}

#[test]
fn missing_provenance_is_a_legacy_not_run() -> Result<(), Box<dyn Error>> {
    let mut value = result_value();
    value["provenance"] = Value::Null;
    let envelope = envelope()?;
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
        &standard(),
        &source(),
        &lock(),
    );
    assert_eq!(verdict, Verdict::NotRun);
    assert!(details.iter().any(|detail| detail.contains("provenance")));
    Ok(())
}

#[test]
fn an_envelope_that_relabels_a_result_is_a_failure() -> Result<(), Box<dyn Error>> {
    let mut sealed = envelope()?;
    sealed.source_sha256 = "f".repeat(64);
    let result = result()?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&sealed),
        &spec,
        &frozen().spec_sha256,
        &sealed.result_sha256,
        Some(&result),
        &standard(),
        &source(),
        &lock(),
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("production provenance"))
    );
    Ok(())
}

#[test]
fn healthy_schema_one_evidence_stops_at_expanded_coverage() -> Result<(), Box<dyn Error>> {
    // `SPEC` is schema 1, so the gate returns at the coverage rule before it can
    // reach the budget-pending branch. The verdict still cannot become PASS, and
    // the reason must name the missing expanded coverage rather than budgets.
    let envelope = envelope()?;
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
        &standard(),
        &source(),
        &lock(),
    );
    assert_eq!(verdict, Verdict::ReviewRequired, "details: {details:?}");
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("Schema 1 covers closed paths only")),
        "details: {details:?}"
    );
    Ok(())
}

#[test]
fn frozen_budgets_cannot_promote_legacy_coverage() -> Result<(), Box<dyn Error>> {
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(2_000),
        max_churn_growth_bytes: Some(0),
    };
    let (verdict, details) = assess_with_details(result_value(), budget, &standard(), &source())?;
    assert_eq!(verdict, Verdict::ReviewRequired, "details: {details:?}");
    Ok(())
}

#[test]
fn cold_phase_that_allocates_nothing_fails() -> Result<(), Box<dyn Error>> {
    let envelope = envelope()?;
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
        &standard(),
        &source(),
        &lock(),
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
    let envelope = envelope()?;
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
        &standard(),
        &source(),
        &lock(),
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
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(999),
        max_churn_growth_bytes: Some(0),
    };
    let envelope = envelope()?;
    let result = result()?;
    let spec = healthy_spec()?;
    let (verdict, details) = assess(
        &frozen(),
        budget,
        Some(&envelope),
        &spec,
        &frozen().spec_sha256,
        &envelope.result_sha256,
        Some(&result),
        &standard(),
        &source(),
        &lock(),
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
    let envelope = envelope()?;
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
        &standard(),
        &source(),
        &lock(),
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|detail| detail.contains("hash")));
    Ok(())
}

#[test]
fn evidence_for_another_source_is_not_run() -> Result<(), Box<dyn Error>> {
    let envelope = envelope()?;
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
        &standard(),
        &"b".repeat(64),
        &lock(),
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

#[test]
fn schema_two_spec_covers_lines_dash_closed_paths_and_lifecycle() -> Result<(), Box<dyn Error>> {
    let spec: ProbeSpec = serde_json::from_str(SPEC_V2)?;
    assert_eq!(spec.schema_version, 2);
    assert!(validate_spec(&spec).is_ok());
    assert_eq!(
        spec.paths.len() + spec.lines.len(),
        spec.paths_alt.len() + spec.lines_alt.len()
    );
    assert!(spec.lines.iter().any(|line| line.dash.is_some()));
    assert!(
        spec.paths
            .iter()
            .any(|path| path.commands.iter().any(|command| command.code == "close"))
    );
    assert!((2..=8).contains(&spec.create_close_iterations));
    Ok(())
}

fn healthy_spec() -> Result<ProbeSpec, Box<dyn Error>> {
    Ok(serde_json::from_str(SPEC)?)
}
