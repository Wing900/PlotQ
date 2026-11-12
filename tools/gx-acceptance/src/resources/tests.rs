use super::types::{Churn, Identity, Phase, SpecCommand, SpecPath};
use super::*;

fn spec() -> ProbeSpec {
    ProbeSpec {
        schema_version: 1,
        width: 640,
        height: 480,
        dpi: 100.0,
        rounds: 4,
        view: [0.0, 10.0, 0.0, 10.0],
        cap: "round".into(),
        join: "round".into(),
        width_points: 2.0,
        paths: vec![SpecPath {
            id: 1,
            tolerance_px: 0.25,
            commands: vec![SpecCommand {
                code: "move".into(),
                points: vec![[1.0, 1.0]],
            }],
        }],
        paths_alt: vec![SpecPath {
            id: 1,
            tolerance_px: 0.25,
            commands: vec![SpecCommand {
                code: "move".into(),
                points: vec![[2.0, 2.0]],
            }],
        }],
    }
}

fn phase(id: &str) -> Phase {
    Phase {
        id: id.into(),
        resident_paths: 0,
        buffer_creations: 0,
        draw_calls: 0,
        curve_count: 1,
        curve_command_count: 1,
        curve_point_capacity: 4,
        curve_run_count: 1,
        curve_command_upload_bytes: 0,
        curve_bound_upload_bytes: 0,
        curve_cap_upload_bytes: 0,
        curve_expansions: 0,
        curve_scanned_commands: 0,
        point_upload_bytes: 0,
        run_id_upload_bytes: 0,
        uniform_upload_bytes: 0,
    }
}

fn healthy() -> ProbeResult {
    let mut phases = PHASES.iter().map(|id| phase(id)).collect::<Vec<_>>();
    phases[0].buffer_creations = 3;
    phases[0].draw_calls = 1;
    phases[0].curve_command_upload_bytes = 120;
    phases[0].curve_expansions = 1;
    phases[2].curve_command_upload_bytes = 120;
    phases[2].curve_expansions = 1;
    phases[4].buffer_creations = 3;
    phases[4].draw_calls = 1;
    phases[4].curve_command_upload_bytes = 120;
    ProbeResult {
        schema_version: 1,
        spec_sha256: HASH.into(),
        identity: Identity {
            adapter: "test".into(),
            backend: "Dx12".into(),
            device_type: "IntegratedGpu".into(),
            driver: "test".into(),
            format: "Rgba8UnormSrgb".into(),
            sample_count: 4,
            release: true,
        },
        path_count: 1,
        rounds: 4,
        phases,
        release: vec![None],
        churn: Churn {
            creations_per_round: vec![3, 3, 3, 3],
            resident_after_clear: vec![0, 0, 0, 0],
            working_set_before_bytes: 1_000,
            working_set_after_bytes: 1_100,
            working_set_growth_bytes: 100,
            peak_rss_bytes: 2_000,
        },
    }
}

const HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn frozen() -> FrozenProbe {
    FrozenProbe {
        spec_sha256: HASH.into(),
        path_count: 1,
        rounds: 4,
    }
}

fn envelope() -> Envelope {
    Envelope {
        schema_version: 1,
        standard_sha256: "a".repeat(64),
        source_sha256: "b".repeat(64),
        spec_sha256: HASH.into(),
        result_sha256: HASH.into(),
    }
}

#[test]
fn healthy_pending_budget_is_review_required() {
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope()),
        &spec(),
        HASH,
        HASH,
        Some(&healthy()),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::ReviewRequired);
    assert!(details.iter().any(|line| line.contains("peak RSS")));
}

#[test]
fn frozen_budgets_pass_when_met() {
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(4_000),
        max_churn_growth_bytes: Some(200),
    };
    let (verdict, _) = assess(
        &frozen(),
        budget,
        Some(&envelope()),
        &spec(),
        HASH,
        HASH,
        Some(&healthy()),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::Pass);
}

#[test]
fn exceeded_budget_fails() {
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(1_000),
        max_churn_growth_bytes: Some(200),
    };
    let (verdict, details) = assess(
        &frozen(),
        budget,
        Some(&envelope()),
        &spec(),
        HASH,
        HASH,
        Some(&healthy()),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("peak_rss_budget")));
}

#[test]
fn stale_source_is_not_run() {
    let (verdict, _) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope()),
        &spec(),
        HASH,
        HASH,
        Some(&healthy()),
        &"a".repeat(64),
        &"c".repeat(64),
    );
    assert_eq!(verdict, Verdict::NotRun);
}

#[test]
fn missing_envelope_is_not_run() {
    let (verdict, _) = assess(
        &frozen(),
        ResourceBudget::default(),
        None,
        &spec(),
        HASH,
        HASH,
        Some(&healthy()),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::NotRun);
}

#[test]
fn edited_spec_fails_the_frozen_hash() {
    let mut edited = spec();
    edited.rounds = 6;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope()),
        &edited,
        HASH,
        HASH,
        Some(&healthy()),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("frozen identity")));
}

#[test]
fn steady_upload_fails() {
    let mut result = healthy();
    result.phases[1].curve_bound_upload_bytes = 64;
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope()),
        &spec(),
        HASH,
        HASH,
        Some(&result),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("steady_is_free")));
}

#[test]
fn lingering_residency_fails() {
    let mut result = healthy();
    result.release = vec![Some("resident".into())];
    let (verdict, details) = assess(
        &frozen(),
        ResourceBudget::default(),
        Some(&envelope()),
        &spec(),
        HASH,
        HASH,
        Some(&result),
        &"a".repeat(64),
        &"b".repeat(64),
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(
        details
            .iter()
            .any(|line| line.contains("release_returns_to_zero"))
    );
}

#[test]
fn spec_validation_rejects_bad_shapes() {
    let mut bad = spec();
    bad.paths[0].commands[0].code = "line".into();
    assert!(validate_spec(&bad).is_err());
    let mut bad = spec();
    bad.rounds = 1;
    assert!(validate_spec(&bad).is_err());
    assert!(validate_spec(&spec()).is_ok());
}
