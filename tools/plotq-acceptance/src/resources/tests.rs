use super::types::{
    Churn, Identity, Phase, Provenance, ScenarioRecord, ScenarioStep, SpecCommand, SpecLine,
    SpecPath,
};
use super::*;

const HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const STANDARD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SOURCE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const LOCK: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const PROGRAM: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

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
        lines: Vec::new(),
        lines_alt: Vec::new(),
        create_close_iterations: 2,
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
        resident_lines: 0,
        line_count: 0,
        point_count: 0,
        data_point_scans: 0,
        dash_line_count: 0,
        dash_vertex_bound: 0,
        dash_upload_bytes: 0,
        dash_scan_points: 0,
        dash_tessellations: 0,
    }
}

fn provenance() -> Provenance {
    Provenance {
        standard_sha256: STANDARD.into(),
        source_sha256: SOURCE.into(),
        spec_sha256: HASH.into(),
        lock_sha256: LOCK.into(),
        program_sha256: PROGRAM.into(),
        produced_unix_seconds: 1,
    }
}

fn healthy() -> ProbeResult {
    let mut phases = PHASES.iter().map(|id| phase(id)).collect::<Vec<_>>();
    phases[0].resident_paths = 1;
    phases[0].buffer_creations = 3;
    phases[0].draw_calls = 1;
    phases[0].curve_command_upload_bytes = 120;
    phases[1].draw_calls = 1;
    phases[2].curve_command_upload_bytes = 120;
    phases[2].curve_expansions = 1;
    phases[3].curve_count = 0;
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
        provenance: Some(provenance()),
        scenarios: Vec::new(),
        notes: Vec::new(),
    }
}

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
        standard_sha256: STANDARD.into(),
        source_sha256: SOURCE.into(),
        spec_sha256: HASH.into(),
        result_sha256: HASH.into(),
        program_sha256: Some(PROGRAM.into()),
        lock_sha256: Some(LOCK.into()),
        produced_unix_seconds: Some(1),
    }
}

fn verdict(
    budget: ResourceBudget,
    envelope: &Envelope,
    spec: &ProbeSpec,
    result: &ProbeResult,
    source: &str,
) -> (Verdict, Vec<String>) {
    assess(
        &frozen(),
        budget,
        Some(envelope),
        spec,
        HASH,
        HASH,
        Some(result),
        STANDARD,
        source,
        LOCK,
    )
}

#[test]
fn pending_budget_with_schema_one_coverage_reports_both_reasons() {
    // The spec in this fixture is schema 1, so the gate stops at the coverage
    // rule. The measured numbers are still reported, and the verdict stays
    // ReviewRequired, which is what a pending budget would also produce.
    let (verdict, details) = verdict(
        ResourceBudget::default(),
        &envelope(),
        &spec(),
        &healthy(),
        SOURCE,
    );
    assert_eq!(verdict, Verdict::ReviewRequired);
    assert!(details.iter().any(|line| line.contains("peak RSS")));
    assert!(
        details
            .iter()
            .any(|line| line.contains("Schema 1 covers closed paths only"))
    );
}

#[test]
fn frozen_budgets_do_not_promote_legacy_coverage() {
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(4_000),
        max_churn_growth_bytes: Some(200),
    };
    let (verdict, details) = verdict(budget, &envelope(), &spec(), &healthy(), SOURCE);
    assert_eq!(verdict, Verdict::ReviewRequired);
    assert!(details.iter().any(|line| line.contains("coverage")));
}

#[test]
fn exceeded_budget_fails() {
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(1_000),
        max_churn_growth_bytes: Some(200),
    };
    let (verdict, details) = verdict(budget, &envelope(), &spec(), &healthy(), SOURCE);
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("peak_rss_budget")));
}

#[test]
fn stale_source_is_not_run() {
    let (verdict, _) = verdict(
        ResourceBudget::default(),
        &envelope(),
        &spec(),
        &healthy(),
        "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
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
        STANDARD,
        SOURCE,
        LOCK,
    );
    assert_eq!(verdict, Verdict::NotRun);
}

#[test]
fn missing_provenance_is_not_run() {
    let mut result = healthy();
    result.provenance = None;
    let (verdict, details) = verdict(
        ResourceBudget::default(),
        &envelope(),
        &spec(),
        &result,
        SOURCE,
    );
    assert_eq!(verdict, Verdict::NotRun);
    assert!(details.iter().any(|line| line.contains("provenance")));
}

#[test]
fn envelope_relabelling_a_result_is_a_failure() {
    let mut sealed = envelope();
    sealed.source_sha256 =
        "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee".into();
    let (verdict, details) = verdict(
        ResourceBudget::default(),
        &sealed,
        &spec(),
        &healthy(),
        "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(
        details
            .iter()
            .any(|line| line.contains("production provenance"))
    );
}

#[test]
fn edited_spec_fails_the_frozen_hash() {
    let mut edited = spec();
    edited.rounds = 6;
    let (verdict, details) = verdict(
        ResourceBudget::default(),
        &envelope(),
        &edited,
        &healthy(),
        SOURCE,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("frozen identity")));
}

#[test]
fn steady_upload_fails() {
    let mut result = healthy();
    result.phases[1].curve_bound_upload_bytes = 64;
    let (verdict, details) = verdict(
        ResourceBudget::default(),
        &envelope(),
        &spec(),
        &result,
        SOURCE,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("steady_is_free")));
}

#[test]
fn lingering_residency_fails() {
    let mut result = healthy();
    result.release = vec![Some("resident".into())];
    let (verdict, details) = verdict(
        ResourceBudget::default(),
        &envelope(),
        &spec(),
        &result,
        SOURCE,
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

#[test]
fn schema_two_requires_lines_dash_and_closed_paths() {
    let mut expanded = spec();
    expanded.schema_version = 2;
    assert!(validate_spec(&expanded).is_err());
    expanded.lines = vec![SpecLine {
        id: 2,
        points: vec![[0.0, 0.0], [1.0, 1.0]],
        dash: None,
    }];
    expanded.lines_alt = expanded.lines.clone();
    assert!(validate_spec(&expanded).is_err());
    expanded.paths[0].commands.push(SpecCommand {
        code: "close".into(),
        points: Vec::new(),
    });
    expanded.paths_alt[0].commands.push(SpecCommand {
        code: "close".into(),
        points: Vec::new(),
    });
    assert!(validate_spec(&expanded).is_err());
    expanded.lines[0].dash = Some(SpecDash {
        pattern: vec![4.0, 2.0],
        offset: 0.0,
        cap: "butt".into(),
        join: "miter".into(),
        miter_limit: 4.0,
    });
    expanded.lines_alt[0].dash = expanded.lines[0].dash.clone();
    assert!(validate_spec(&expanded).is_ok());
}

fn scenario(id: &str, steps: Vec<ScenarioStep>) -> ScenarioRecord {
    ScenarioRecord {
        id: id.into(),
        object_count: 1,
        steps,
    }
}

fn step(action: &str) -> ScenarioStep {
    ScenarioStep {
        action: action.into(),
        resident: 1,
        buffer_creations: 1,
        draw_calls: 1,
        point_upload_bytes: 64,
        data_point_scans: 8,
        curve_expansions: 1,
        dash_tessellations: 1,
        dash_upload_bytes: 32,
        rss_bytes: None,
    }
}

fn expanded_result() -> ProbeResult {
    let mut phases = PHASES.iter().map(|_| phase("")).collect::<Vec<_>>();
    for (index, id) in PHASES.iter().enumerate() {
        phases[index].id = (*id).into();
    }
    for phase in &mut phases[..3] {
        phase.curve_count = 1;
        phase.line_count = 1;
        phase.dash_line_count = 1;
        phase.resident_paths = 1;
        phase.resident_lines = 1;
    }
    phases[0].buffer_creations = 2;
    phases[0].curve_command_upload_bytes = 100;
    phases[0].point_upload_bytes = 100;
    phases[0].dash_upload_bytes = 30;
    phases[0].draw_calls = 4;
    phases[0].dash_tessellations = 1;
    phases[1].draw_calls = 4;
    phases[2].curve_command_upload_bytes = 100;
    phases[2].point_upload_bytes = 100;
    phases[2].data_point_scans = 16;
    phases[2].dash_upload_bytes = 30;
    phases[2].dash_tessellations = 1;
    phases[2].curve_expansions = 1;
    phases[2].draw_calls = 4;
    phases[3].resident_paths = 0;
    phases[3].resident_lines = 0;
    phases[3].curve_count = 0;
    phases[3].line_count = 0;
    phases[3].dash_line_count = 0;
    phases[3].draw_calls = 0;
    phases[4].buffer_creations = 2;
    phases[4].point_upload_bytes = 100;
    phases[4].curve_command_upload_bytes = 100;
    phases[4].draw_calls = 4;

    let mut line2d = vec![
        step("cold"),
        step("steady"),
        step("update"),
        step("remove"),
        step("recreate"),
    ];
    line2d[1].buffer_creations = 0;
    line2d[1].point_upload_bytes = 0;
    line2d[1].data_point_scans = 0;
    line2d[2].buffer_creations = 0;
    line2d[3].resident = 0;
    let mut dash = vec![step("cold"), step("steady"), step("update")];
    dash[1].dash_tessellations = 0;
    dash[1].dash_upload_bytes = 0;
    let mut curve = vec![step("cold"), step("steady"), step("update")];
    curve[1].curve_expansions = 0;
    let mut capacity = vec![step("small"), step("grow"), step("shrink"), step("reuse")];
    capacity[2].buffer_creations = 0;
    capacity[3].buffer_creations = 0;
    let mut remove = vec![step("draw"), step("remove"), step("clear"), step("empty")];
    remove[0].resident = 2;
    remove[1].resident = 1;
    remove[2].resident = 0;
    remove[3].resident = 0;
    remove[3].draw_calls = 0;
    let mut multi = vec![
        step("a_cold"),
        step("b_cold"),
        step("a_clear"),
        step("b_draw"),
    ];
    multi[2].resident = 0;
    let mut create = vec![
        step("create_draw_drop"),
        step("create_draw_drop"),
        step("after_drop"),
    ];
    create[2].resident = 0;
    create[2].buffer_creations = 0;
    create[2].draw_calls = 0;
    ProbeResult {
        schema_version: 2,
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
        path_count: 2,
        rounds: 4,
        phases,
        release: vec![None, None],
        churn: Churn {
            creations_per_round: vec![2, 2, 2, 2],
            resident_after_clear: vec![0, 0, 0, 0],
            working_set_before_bytes: 1_000,
            working_set_after_bytes: 1_100,
            working_set_growth_bytes: 100,
            peak_rss_bytes: 2_000,
        },
        provenance: Some(provenance()),
        scenarios: vec![
            scenario("line2d", line2d),
            scenario("dash", dash),
            scenario("curve_close", curve),
            scenario("capacity", capacity),
            scenario("remove_clear", remove),
            scenario("multi_renderer", multi),
            scenario("create_close", create),
        ],
        notes: Vec::new(),
    }
}

fn expanded_spec() -> ProbeSpec {
    let mut expanded = spec();
    expanded.schema_version = 2;
    expanded.paths[0].commands.push(SpecCommand {
        code: "close".into(),
        points: Vec::new(),
    });
    expanded.paths_alt[0].commands.push(SpecCommand {
        code: "close".into(),
        points: Vec::new(),
    });
    expanded.lines = vec![SpecLine {
        id: 2,
        points: vec![[0.0, 0.0], [1.0, 1.0]],
        dash: Some(SpecDash {
            pattern: vec![4.0, 2.0],
            offset: 0.0,
            cap: "butt".into(),
            join: "miter".into(),
            miter_limit: 4.0,
        }),
    }];
    expanded.lines_alt = expanded.lines.clone();
    expanded
}

#[test]
fn schema_two_complete_coverage_with_pending_budgets_is_review_required() {
    let expanded = expanded_spec();
    let result = expanded_result();
    let frozen = FrozenProbe {
        spec_sha256: HASH.into(),
        path_count: 2,
        rounds: 4,
    };
    let mut sealed = envelope();
    sealed.schema_version = 2;
    let (verdict, details) = assess(
        &frozen,
        ResourceBudget::default(),
        Some(&sealed),
        &expanded,
        HASH,
        HASH,
        Some(&result),
        STANDARD,
        SOURCE,
        LOCK,
    );
    assert_eq!(verdict, Verdict::ReviewRequired, "{details:?}");
    assert!(details.iter().any(|line| line.contains("pending")));
}

#[test]
fn schema_two_complete_coverage_can_pass_with_frozen_budgets() {
    let mut expanded = expanded_spec();
    let mut result = expanded_result();
    let mut frozen = FrozenProbe {
        spec_sha256: HASH.into(),
        path_count: 2,
        rounds: 4,
    };
    let budget = ResourceBudget {
        max_peak_rss_bytes: Some(4_000),
        max_churn_growth_bytes: Some(200),
    };
    let mut sealed = envelope();
    sealed.schema_version = 2;
    let (verdict, details) = assess(
        &frozen,
        budget,
        Some(&sealed),
        &expanded,
        HASH,
        HASH,
        Some(&result),
        STANDARD,
        SOURCE,
        LOCK,
    );
    assert_eq!(verdict, Verdict::Pass, "{details:?}");
    result.scenarios.pop();
    frozen.path_count = 2;
    let (verdict, details) = assess(
        &frozen,
        ResourceBudget::default(),
        Some(&sealed),
        &expanded,
        HASH,
        HASH,
        Some(&result),
        STANDARD,
        SOURCE,
        LOCK,
    );
    assert_eq!(verdict, Verdict::Fail);
    assert!(details.iter().any(|line| line.contains("create_close")));
    expanded.create_close_iterations = 3;
    assert!(validate_spec(&expanded).is_ok());
}
