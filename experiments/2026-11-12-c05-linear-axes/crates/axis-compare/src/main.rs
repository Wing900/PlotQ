//! Offline comparator for the first C05 linear-axis slice.
//!
//! Commands:
//!   validate-scenes --scenes <path>
//!   compare --scenes <path> --oracle <path> [--candidate <path>]
//!           [--out <path>] [--geometry-tolerance-px <f64>]
//!           [--data-tolerance-ulps <u64>] [--generated-at <text>]
//!   negative --scenes <path> --oracle <path> --candidate <path> [--out <path>]
//!
//! Exit codes: 0 MATCH, 2 DIFF, 3 NOT_RUN, 4 FAIL_STRUCTURE,
//! 5 REVIEW_REQUIRED, 1 usage or IO error. `negative` exits 0 when every case
//! observes its designed status and 4 otherwise; it never reports MATCH.

mod compare;
mod hash;
mod model;
mod negative;
mod report;
mod validate;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::process;

use serde::de::DeserializeOwned;

use crate::compare::{Tolerances, compare_scenes};
use crate::model::{CandidateFile, Issue, OracleFile, SceneFile, Severity};
use crate::report::{
    ComparisonReport, IdentitySummary, REPORT_SCHEMA_VERSION, SceneReport, Summary,
    ThresholdSummary,
};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => process::exit(code),
        Err(message) => {
            eprintln!("error: {message}");
            process::exit(1);
        }
    }
}

fn run(args: &[String]) -> Result<i32, String> {
    let Some(command) = args.first() else {
        print_usage();
        return Ok(1);
    };
    let flags = parse_flags(&args[1..])?;
    if flags.contains_key("help") {
        print_usage();
        return Ok(0);
    }
    match command.as_str() {
        "validate-scenes" => run_validate(&flags),
        "compare" => run_compare(&flags),
        "negative" => negative::run(&flags),
        other => Err(format!("unknown command {other}")),
    }
}

fn run_validate(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    reject_unknown(flags, &["scenes"])?;
    let scenes_path = require(flags, "scenes")?;
    let scenes: SceneFile = read_json(scenes_path)?;
    let issues = validate::validate_scene_file(&scenes);
    print_issues(&issues);
    if validate::errors_only(&issues) {
        Ok(4)
    } else {
        println!(
            "scenes ok: {} solved, {} rejects",
            scenes.scenes.len(),
            scenes.rejects.len()
        );
        Ok(0)
    }
}

fn run_compare(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    reject_unknown(
        flags,
        &[
            "scenes",
            "oracle",
            "candidate",
            "out",
            "geometry-tolerance-px",
            "data-tolerance-ulps",
            "generated-at",
        ],
    )?;
    let scenes_path = require(flags, "scenes")?;
    let oracle_path = require(flags, "oracle")?;
    let candidate_path = flags.get("candidate");
    let out_path = flags.get("out");
    let tolerances = Tolerances {
        geometry_px: optional_f64(flags, "geometry-tolerance-px", 1e-6)?,
        data_ulps: optional_u64(flags, "data-tolerance-ulps", 0)?,
    };
    if !tolerances.geometry_px.is_finite() || tolerances.geometry_px < 0.0 {
        return Err("--geometry-tolerance-px must be finite and non-negative".to_owned());
    }

    let scenes: SceneFile = read_json(scenes_path)?;
    let oracle: OracleFile = read_json(oracle_path)?;
    let candidate = match candidate_path {
        Some(path) => Some(read_json::<CandidateFile>(path)?),
        None => None,
    };

    let (report, code) = build_report(
        &scenes,
        &oracle,
        candidate.as_ref(),
        &tolerances,
        flags.get("generated-at").cloned(),
    );

    let rendered = serde_json::to_string_pretty(&report)
        .map_err(|error| format!("failed to encode report: {error}"))?;
    if let Some(path) = out_path {
        fs::write(path, format!("{rendered}\n"))
            .map_err(|error| format!("failed to write {path}: {error}"))?;
    } else {
        println!("{rendered}");
    }

    println!("status: {}", report.status);
    println!(
        "scenes: {} match, {} diff, {} structure_fail, {} review, {} not_run",
        report.summary.scenes_match,
        report.summary.scenes_diff,
        report.summary.scenes_structure_fail,
        report.summary.scenes_review_required,
        report.summary.scenes_not_run
    );
    println!("diffs: {}", report.summary.diffs_total);
    println!(
        "max_geometry_error_px: {:.9}",
        report.summary.max_geometry_error_px
    );

    Ok(code)
}

/// Run the full gate set and comparison once. Shared by `compare` and
/// `negative` so both commands measure the same thing.
fn build_report(
    scenes: &SceneFile,
    oracle: &OracleFile,
    candidate: Option<&CandidateFile>,
    tolerances: &Tolerances,
    generated_at: Option<String>,
) -> (ComparisonReport, i32) {
    let mut issues = validate::validate_scene_file(scenes);
    issues.extend(validate::validate_oracle(oracle, scenes));
    if let Some(candidate) = candidate {
        issues.extend(validate::validate_candidate(candidate, scenes));
        issues.extend(validate::cross_check(oracle, candidate));
    }

    let (scene_reports, summary) = match candidate {
        Some(candidate) => compare_scenes(oracle, candidate, scenes, tolerances),
        None => {
            let reports = scenes
                .scenes
                .iter()
                .map(|scene| SceneReport {
                    id: scene.id.clone(),
                    status: "NOT_RUN".to_owned(),
                    diffs: Vec::new(),
                    max_geometry_error_px: 0.0,
                    max_label_anchor_error_px: 0.0,
                    issues: vec![Issue::warning(
                        "candidate_missing",
                        format!("scene[{}]", scene.id),
                        "no candidate file was supplied",
                    )],
                })
                .collect();
            let summary = Summary {
                scenes_total: scenes.scenes.len(),
                scenes_not_run: scenes.scenes.len(),
                ..Summary::default()
            };
            (reports, summary)
        }
    };

    let status = overall_status(&issues, &scene_reports, candidate.is_some());
    let report = ComparisonReport {
        report_schema_version: REPORT_SCHEMA_VERSION,
        suite_id: scenes.suite_id.clone(),
        status: status.clone(),
        acceptance: "NOT_CLAIMED".to_owned(),
        generated_at,
        thresholds: ThresholdSummary {
            status: "PROPOSED_NOT_FROZEN".to_owned(),
            data_value: "exact_f64_bits_or_ulp_distance".to_owned(),
            data_tolerance_ulps: tolerances.data_ulps,
            geometry_px: tolerances.geometry_px,
            geometry_unit: "px".to_owned(),
            label_text: "exact_string".to_owned(),
            rationale: "pure f64 affine transforms and one pt*dpi/72 boundary; label anchors carry no glyph metrics".to_owned(),
        },
        identity: identity_summary(Some(oracle), candidate),
        scenes: scene_reports,
        summary,
        issues,
    };
    let code = status_code(&report.status);
    (report, code)
}

fn status_code(status: &str) -> i32 {
    match status {
        "MATCH" => 0,
        "DIFF" => 2,
        "NOT_RUN" => 3,
        "FAIL_STRUCTURE" => 4,
        "REVIEW_REQUIRED" => 5,
        _ => 4,
    }
}

fn overall_status(issues: &[Issue], scenes: &[SceneReport], candidate_present: bool) -> String {
    let has_errors = issues.iter().any(|issue| issue.severity == Severity::Error)
        || scenes.iter().any(|scene| scene.status == "FAIL_STRUCTURE");
    if has_errors {
        return "FAIL_STRUCTURE".to_owned();
    }
    if !candidate_present {
        return "NOT_RUN".to_owned();
    }
    if scenes.iter().any(|scene| scene.status == "DIFF") {
        return "DIFF".to_owned();
    }
    if scenes.iter().any(|scene| scene.status == "NOT_RUN") {
        return "NOT_RUN".to_owned();
    }
    if issues
        .iter()
        .any(|issue| issue.severity == Severity::Warning)
        || scenes.iter().any(|scene| scene.status == "REVIEW_REQUIRED")
    {
        return "REVIEW_REQUIRED".to_owned();
    }
    "MATCH".to_owned()
}

fn identity_summary(
    oracle: Option<&OracleFile>,
    candidate: Option<&CandidateFile>,
) -> IdentitySummary {
    let mut checks = Vec::new();
    if let Some(oracle) = oracle {
        checks.push(format!(
            "oracle: matplotlib {} / {}",
            oracle.identity.reference.matplotlib_version, oracle.identity.reference.backend
        ));
        checks.push(format!(
            "oracle source: {} ({})",
            oracle.identity.source_reference.commit, oracle.identity.source_reference.describe
        ));
        checks.push(format!(
            "oracle input sha256: {}",
            oracle.identity.scenes_sha256
        ));
    }
    if let Some(candidate) = candidate {
        checks.push(format!(
            "candidate: {} / {}",
            candidate.identity.implementation.name, candidate.identity.implementation.revision
        ));
        checks.push(format!(
            "candidate input sha256: {}",
            candidate.identity.scenes_sha256
        ));
    }
    IdentitySummary {
        oracle_scenes_sha256: oracle.map(|o| o.identity.scenes_sha256.clone()),
        candidate_scenes_sha256: candidate.map(|c| c.identity.scenes_sha256.clone()),
        oracle_matplotlib_version: oracle.map(|o| o.identity.reference.matplotlib_version.clone()),
        oracle_backend: oracle.map(|o| o.identity.reference.backend.clone()),
        oracle_source_commit: oracle.map(|o| o.identity.source_reference.commit.clone()),
        oracle_source_describe: oracle.map(|o| o.identity.source_reference.describe.clone()),
        candidate_implementation: candidate.map(|c| c.identity.implementation.name.clone()),
        candidate_revision: candidate.map(|c| c.identity.implementation.revision.clone()),
        checks,
    }
}

fn parse_flags(args: &[String]) -> Result<BTreeMap<String, String>, String> {
    let mut flags = BTreeMap::new();
    let mut index = 0;
    while index < args.len() {
        let key = &args[index];
        if key == "--help" {
            flags.insert("help".to_owned(), "true".to_owned());
            index += 1;
            continue;
        }
        let Some(name) = key.strip_prefix("--") else {
            return Err(format!("unexpected argument {key}"));
        };
        if name.is_empty() {
            return Err("empty flag name".to_owned());
        }
        let Some(value) = args.get(index + 1) else {
            return Err(format!("flag {key} has no value"));
        };
        flags.insert(name.to_owned(), value.clone());
        index += 2;
    }
    Ok(flags)
}

fn reject_unknown(flags: &BTreeMap<String, String>, allowed: &[&str]) -> Result<(), String> {
    for key in flags.keys() {
        if key == "help" {
            continue;
        }
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unknown flag --{key}"));
        }
    }
    Ok(())
}

fn require<'a>(flags: &'a BTreeMap<String, String>, key: &str) -> Result<&'a str, String> {
    flags
        .get(key)
        .map(String::as_str)
        .ok_or_else(|| format!("missing required flag --{key}"))
}

fn optional_f64(flags: &BTreeMap<String, String>, key: &str, default: f64) -> Result<f64, String> {
    match flags.get(key) {
        Some(value) => value
            .parse::<f64>()
            .map_err(|error| format!("--{key}: {error}")),
        None => Ok(default),
    }
}

fn optional_u64(flags: &BTreeMap<String, String>, key: &str, default: u64) -> Result<u64, String> {
    match flags.get(key) {
        Some(value) => value
            .parse::<u64>()
            .map_err(|error| format!("--{key}: {error}")),
        None => Ok(default),
    }
}

fn read_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let text =
        fs::read_to_string(path).map_err(|error| format!("failed to read {path}: {error}"))?;
    serde_json::from_str(&text).map_err(|error| format!("failed to parse {path}: {error}"))
}

fn print_issues(issues: &[Issue]) {
    for issue in issues {
        println!(
            "{:?} {} at {}: {}",
            issue.severity, issue.code, issue.location, issue.message
        );
    }
}

fn print_usage() {
    println!(
        "axis-compare: offline C05 linear-axis comparator\n\
         \n\
         validate-scenes --scenes <path>\n\
         compare --scenes <path> --oracle <path> [--candidate <path>] [--out <path>]\n\
         \x20       [--geometry-tolerance-px <f64>] [--data-tolerance-ulps <u64>]\n\
         \x20       [--generated-at <text>]\n\
         negative --scenes <path> --oracle <path> --candidate <path> [--out <path>]\n\
         \n\
         Exit codes: 0 MATCH, 2 DIFF, 3 NOT_RUN, 4 FAIL_STRUCTURE,\n\
         5 REVIEW_REQUIRED, 1 usage or IO error.\n\
         negative: 0 every designed status observed, 4 otherwise."
    );
}
