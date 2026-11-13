//! Runnable negative cases for the C05 comparator.
//!
//! Every run starts with a positive control: the unmutated candidate must pass
//! the full gate set and compare as `MATCH` through the same
//! [`crate::build_report`] path as `compare`. When the control fails, no
//! mutation is evaluated and the run is reported as `NOT_RUN`, so a fixture
//! that already disagrees cannot lend its existing errors to a negative case.
//!
//! Each case then applies one deterministic in-memory mutation and passes only
//! when the status is the designed one *and* at least one evidence entry
//! appears that the control did not already contain: a new diff location or
//! the expected issue code. No input file is modified and no case can report
//! MATCH as success.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::compare::Tolerances;
use crate::model::{CandidateFile, OracleFile, SceneFile, Severity, TickOutput};
use crate::report::ComparisonReport;
use crate::{build_report, read_json, reject_unknown, require};

const REPORT_SCHEMA_VERSION: u32 = 1;
/// Evidence entries copied into the JSON artifact; the count stays exact.
const EVIDENCE_SAMPLE: usize = 8;

/// One designed case.
struct Case {
    id: &'static str,
    expected_status: &'static str,
    expected_evidence: &'static [&'static str],
    observed_status: String,
    evidence: Vec<String>,
    detail: String,
}

impl Case {
    /// A case is detected only when the designed status appears and at least
    /// one new evidence entry matches the declared expectation.
    fn detected(&self) -> bool {
        self.observed_status == self.expected_status
            && self
                .expected_evidence
                .iter()
                .any(|needle| self.evidence.iter().any(|entry| entry.contains(needle)))
    }
}

/// Diff locations and issue codes observed in one comparison report.
#[derive(Default)]
struct Evidence {
    entries: BTreeSet<String>,
}

impl Evidence {
    fn from_report(report: &ComparisonReport) -> Self {
        let mut entries = BTreeSet::new();
        for issue in &report.issues {
            entries.insert(format!("issue:{}", issue.code));
        }
        for scene in &report.scenes {
            for issue in &scene.issues {
                entries.insert(format!("issue:{}", issue.code));
            }
            for diff in &scene.diffs {
                entries.insert(format!("diff:{}:{}", diff.scene_id, diff.field));
            }
        }
        Self { entries }
    }

    fn new_since(&self, baseline: &Evidence) -> Vec<String> {
        self.entries
            .difference(&baseline.entries)
            .cloned()
            .collect()
    }
}

/// The positive control must be a clean MATCH before any mutation runs.
fn preflight(report: &ComparisonReport, code: i32) -> Result<(), String> {
    if report.status == "MATCH" && code == 0 {
        return Ok(());
    }
    let detail = match report.status.as_str() {
        "FAIL_STRUCTURE" => "the fixture fails the structural gates",
        "DIFF" => "the fixture is structurally valid but numerically DIFF",
        "NOT_RUN" => "the fixture produced no candidate comparison",
        "REVIEW_REQUIRED" => "the fixture requires review",
        _ => "the fixture did not reach MATCH",
    };
    Err(format!(
        "positive control must be MATCH, observed {}: {detail}",
        report.status
    ))
}

/// Run every designed negative case.
pub(crate) fn run(flags: &BTreeMap<String, String>) -> Result<i32, String> {
    reject_unknown(flags, &["scenes", "oracle", "candidate", "out"])?;
    let scenes_path = require(flags, "scenes")?;
    let oracle_path = require(flags, "oracle")?;
    let candidate_path = require(flags, "candidate")?;

    let scenes: SceneFile = read_json(scenes_path)?;
    let oracle: OracleFile = read_json(oracle_path)?;
    let candidate: CandidateFile = read_json(candidate_path)?;
    let tolerances = Tolerances::default();

    let (control, control_code) =
        build_report(&scenes, &oracle, Some(&candidate), &tolerances, None);
    if let Err(message) = preflight(&control, control_code) {
        for issue in &control.issues {
            println!(
                "{:?} {} at {}: {}",
                issue.severity, issue.code, issue.location, issue.message
            );
        }
        for scene in &control.scenes {
            for issue in &scene.issues {
                println!(
                    "{:?} {} at {}: {}",
                    issue.severity, issue.code, issue.location, issue.message
                );
            }
        }
        println!(
            "positive control: {} ({} diffs, {} structural errors)",
            control.status,
            control.summary.diffs_total,
            error_count(&control)
        );
        println!("{message}");
        println!(
            "negative cases were not evaluated; the fixture does not satisfy the positive control"
        );
        write_artifact(flags, &scenes, &control, &[], "NOT_RUN")?;
        return Ok(4);
    }

    println!(
        "positive control: MATCH ({} scenes, {} diffs)",
        control.summary.scenes_total, control.summary.diffs_total
    );
    let baseline = Evidence::from_report(&control);
    let fixture = Fixture {
        scenes: &scenes,
        oracle: &oracle,
        tolerances: &tolerances,
        baseline: &baseline,
    };
    let mut cases = Vec::new();

    let mut scaled = candidate.clone();
    let touched = scale_tick_segments(&mut scaled, &scenes);
    cases.push(fixture.observe(
        "missing-dpi-conversion",
        "DIFF",
        &[".segment_px"],
        scaled,
        touched,
        "tick segments rescaled by 72/dpi about their anchor",
    ));

    let mut mirrored = candidate.clone();
    let touched = mirror_y(&mut mirrored, &scenes);
    cases.push(fixture.observe(
        "y-flip",
        "DIFF",
        &[".segment_px"],
        mirrored,
        touched,
        "every display point mirrored with y' = canvas_height - y",
    ));

    let mut drawn = candidate.clone();
    let touched = draw_undrawn_ticks(&mut drawn);
    cases.push(fixture.observe(
        "draw-out-of-range-ticks",
        "DIFF",
        &[".drawn"],
        drawn,
        touched,
        "every undrawn located tick marked drawn with a neighbour's geometry",
    ));

    let mut tampered = candidate.clone();
    tamper_identity(&mut tampered);
    cases.push(fixture.observe(
        "tampered-identity",
        "FAIL_STRUCTURE",
        &["candidate_provenance_input"],
        tampered,
        1,
        "one hex digit of identity.scenes_sha256 flipped",
    ));

    let (report, _) = build_report(&scenes, &oracle, None, &tolerances, None);
    let evidence = Evidence::from_report(&report).new_since(&baseline);
    cases.push(Case {
        id: "missing-candidate",
        expected_status: "NOT_RUN",
        expected_evidence: &["candidate_missing"],
        observed_status: report.status.clone(),
        evidence,
        detail: "no candidate file supplied; the report must not match".to_owned(),
    });

    let missing_path = format!("{scenes_path}.absent-missing-input");
    if Path::new(&missing_path).exists() {
        return Err(format!(
            "{missing_path} exists; the missing-input case needs an absent path"
        ));
    }
    let (observed_status, evidence) = match read_json::<SceneFile>(&missing_path) {
        Ok(_) => ("PARSED_UNEXPECTEDLY".to_owned(), Vec::new()),
        Err(error) => ("IO_ERROR".to_owned(), vec![format!("io:{error}")]),
    };
    cases.push(Case {
        id: "missing-input",
        expected_status: "IO_ERROR",
        expected_evidence: &["failed to read"],
        observed_status,
        evidence,
        detail: "an absent scenes file must fail before any status is produced".to_owned(),
    });

    let all_detected = cases.iter().all(Case::detected);
    for case in &cases {
        let verdict = if case.detected() { "ok" } else { "MISMATCH" };
        println!(
            "{:<28} expected {:<16} observed {:<16} new evidence {:<4} {:<8} {}",
            case.id,
            case.expected_status,
            case.observed_status,
            case.evidence.len(),
            verdict,
            case.detail
        );
    }
    println!(
        "negative: {} of {} expectations observed",
        cases.iter().filter(|case| case.detected()).count(),
        cases.len()
    );

    write_artifact(
        flags,
        &scenes,
        &control,
        &cases,
        if all_detected {
            "EXPECTATIONS_OBSERVED"
        } else {
            "EXPECTATION_MISMATCH"
        },
    )?;

    Ok(if all_detected { 0 } else { 4 })
}

fn write_artifact(
    flags: &BTreeMap<String, String>,
    scenes: &SceneFile,
    control: &ComparisonReport,
    cases: &[Case],
    status: &'static str,
) -> Result<(), String> {
    let Some(path) = flags.get("out") else {
        return Ok(());
    };
    let artifact = NegativeReport {
        report_schema_version: REPORT_SCHEMA_VERSION,
        suite_id: scenes.suite_id.clone(),
        status,
        acceptance: "NOT_CLAIMED",
        positive_control: ControlReport {
            status: control.status.clone(),
            diffs: control.summary.diffs_total,
            structural_errors: error_count(control),
        },
        cases: cases.iter().map(CaseReport::from).collect(),
    };
    let rendered = serde_json::to_string_pretty(&artifact)
        .map_err(|error| format!("failed to encode negative report: {error}"))?;
    fs::write(path, format!("{rendered}\n"))
        .map_err(|error| format!("failed to write {path}: {error}"))
}

fn error_count(report: &ComparisonReport) -> usize {
    report
        .issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error)
        .count()
        + report
            .scenes
            .iter()
            .flat_map(|scene| &scene.issues)
            .filter(|issue| issue.severity == Severity::Error)
            .count()
}

/// Shared fixture references for every mutated candidate.
struct Fixture<'a> {
    scenes: &'a SceneFile,
    oracle: &'a OracleFile,
    tolerances: &'a Tolerances,
    baseline: &'a Evidence,
}

impl Fixture<'_> {
    #[allow(clippy::too_many_arguments)]
    fn observe(
        &self,
        id: &'static str,
        expected_status: &'static str,
        expected_evidence: &'static [&'static str],
        candidate: CandidateFile,
        touched: usize,
        description: &'static str,
    ) -> Case {
        if touched == 0 {
            return Case {
                id,
                expected_status,
                expected_evidence,
                observed_status: "SKIP".to_owned(),
                evidence: Vec::new(),
                detail: format!("{description}: no mutation target in the fixture"),
            };
        }
        let (report, _) = build_report(
            self.scenes,
            self.oracle,
            Some(&candidate),
            self.tolerances,
            None,
        );
        let evidence = Evidence::from_report(&report).new_since(self.baseline);
        Case {
            id,
            expected_status,
            expected_evidence,
            observed_status: report.status.clone(),
            evidence,
            detail: format!("{description}; {}", describe(&report)),
        }
    }
}

fn describe(report: &ComparisonReport) -> String {
    if let Some(issue) = report
        .issues
        .iter()
        .find(|issue| issue.severity == Severity::Error)
    {
        return format!("first error {} at {}", issue.code, issue.location);
    }
    if let Some(diff) = report
        .scenes
        .iter()
        .flat_map(|scene| scene.diffs.iter())
        .next()
    {
        return format!("first diff {} ({})", diff.field, diff.kind);
    }
    format!("{} scenes compared", report.summary.scenes_total)
}

fn scene_dpi(scenes: &SceneFile, id: &str) -> Option<f64> {
    scenes
        .scenes
        .iter()
        .find(|scene| scene.id == id)
        .map(|scene| scene.canvas.dpi)
}

fn scene_height(scenes: &SceneFile, id: &str) -> Option<f64> {
    scenes
        .scenes
        .iter()
        .find(|scene| scene.id == id)
        .map(|scene| f64::from(scene.canvas.height_px))
}

/// Simulate a candidate that kept tick lengths in points: every drawn segment
/// is scaled by `72/dpi` about its anchor. The anchor stays correct, so the
/// detection is geometric.
fn scale_tick_segments(candidate: &mut CandidateFile, scenes: &SceneFile) -> usize {
    let mut touched = 0;
    for output in &mut candidate.scenes {
        let Some(dpi) = scene_dpi(scenes, &output.id) else {
            continue;
        };
        if !dpi.is_finite() || dpi <= 0.0 {
            continue;
        }
        let factor = 72.0 / dpi;
        for axis in [&mut output.x, &mut output.y].into_iter().flatten() {
            for tick in &mut axis.ticks {
                if !tick.drawn {
                    continue;
                }
                let (Some(anchor), Some(segment)) = (tick.anchor_px, tick.segment_px.as_mut())
                else {
                    continue;
                };
                let mut changed = false;
                for point in segment.iter_mut() {
                    let original = [point[0], point[1]];
                    point[0] = anchor[0] + (original[0] - anchor[0]) * factor;
                    point[1] = anchor[1] + (original[1] - anchor[1]) * factor;
                    changed |= point[0] != original[0] || point[1] != original[1];
                }
                if changed {
                    touched += 1;
                }
            }
        }
    }
    touched
}

/// Simulate a top-left display origin: every solved display point is mirrored.
fn mirror_y(candidate: &mut CandidateFile, scenes: &SceneFile) -> usize {
    let mut touched = 0;
    for output in &mut candidate.scenes {
        let Some(height) = scene_height(scenes, &output.id) else {
            continue;
        };
        if let Some(spines) = &mut output.spines {
            for spine in spines.values_mut() {
                for point in &mut spine.endpoints_px {
                    point[1] = height - point[1];
                }
            }
        }
        for axis in [&mut output.x, &mut output.y].into_iter().flatten() {
            for tick in &mut axis.ticks {
                if let Some(point) = &mut tick.anchor_px {
                    point[1] = height - point[1];
                }
                if let Some(point) = &mut tick.label_anchor_px {
                    point[1] = height - point[1];
                }
                if let Some(segment) = &mut tick.segment_px {
                    for point in segment {
                        point[1] = height - point[1];
                    }
                }
            }
        }
        touched += 1;
    }
    touched
}

/// Simulate a candidate that draws every located tick. Undrawn ticks receive a
/// drawn neighbour's geometry so the file still satisfies the output gate; the
/// comparison then sees the `drawn` flag differ.
fn draw_undrawn_ticks(candidate: &mut CandidateFile) -> usize {
    let mut touched = 0;
    for output in &mut candidate.scenes {
        for axis in [&mut output.x, &mut output.y].into_iter().flatten() {
            let Some(template) = axis.ticks.iter().find(|tick| tick.drawn).cloned() else {
                continue;
            };
            let Some(geometry) = drawn_geometry(&template) else {
                continue;
            };
            for tick in &mut axis.ticks {
                if tick.drawn {
                    continue;
                }
                tick.drawn = true;
                tick.anchor_px = Some(geometry.anchor);
                tick.segment_px = Some(geometry.segment.clone());
                tick.label_text = Some(geometry.label_text.clone());
                tick.label_anchor_px = Some(geometry.label_anchor);
                tick.label_ha = Some(geometry.label_ha.clone());
                tick.label_va = Some(geometry.label_va.clone());
                touched += 1;
            }
        }
    }
    touched
}

struct DrawnGeometry {
    anchor: [f64; 2],
    segment: Vec<[f64; 2]>,
    label_anchor: [f64; 2],
    label_text: String,
    label_ha: String,
    label_va: String,
}

fn drawn_geometry(tick: &TickOutput) -> Option<DrawnGeometry> {
    Some(DrawnGeometry {
        anchor: tick.anchor_px?,
        segment: tick.segment_px.clone()?,
        label_anchor: tick.label_anchor_px?,
        label_text: tick.label_text.clone()?,
        label_ha: tick.label_ha.clone()?,
        label_va: tick.label_va.clone()?,
    })
}

/// Flip one hex digit of the input identity; the provenance captures still
/// carry the original digest, so the identity gates must reject the file.
fn tamper_identity(candidate: &mut CandidateFile) {
    let hash = &mut candidate.identity.scenes_sha256;
    if hash.is_empty() {
        return;
    }
    let replacement = match hash.as_bytes()[0] {
        b'0' => "1",
        _ => "0",
    };
    hash.replace_range(0..1, replacement);
}

#[derive(Serialize)]
struct NegativeReport {
    report_schema_version: u32,
    suite_id: String,
    status: &'static str,
    acceptance: &'static str,
    positive_control: ControlReport,
    cases: Vec<CaseReport>,
}

#[derive(Serialize)]
struct ControlReport {
    status: String,
    diffs: usize,
    structural_errors: usize,
}

#[derive(Serialize)]
struct CaseReport {
    id: &'static str,
    expected_status: &'static str,
    observed_status: String,
    detected: bool,
    expected_evidence: &'static [&'static str],
    new_evidence: Vec<String>,
    new_evidence_total: usize,
    detail: String,
}

impl From<&Case> for CaseReport {
    fn from(case: &Case) -> Self {
        Self {
            id: case.id,
            expected_status: case.expected_status,
            observed_status: case.observed_status.clone(),
            detected: case.detected(),
            expected_evidence: case.expected_evidence,
            new_evidence: case
                .evidence
                .iter()
                .take(EVIDENCE_SAMPLE)
                .cloned()
                .collect(),
            new_evidence_total: case.evidence.len(),
            detail: case.detail.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Compile-only regression for the positive control. These tests model the
    //! fixture outcomes the control distinguishes: a structurally valid report
    //! that already carries a numeric diff, a clean MATCH, and a structural
    //! failure. They are compiled by `cargo check --all-targets` and are not
    //! executed in this round.
    use serde_json::json;

    use super::*;
    use crate::model::Issue;
    use crate::report::{
        Diff, IdentitySummary, REPORT_SCHEMA_VERSION, SceneReport, Summary, ThresholdSummary,
    };

    fn report(status: &str, diffs: Vec<Diff>, issues: Vec<Issue>) -> ComparisonReport {
        ComparisonReport {
            report_schema_version: REPORT_SCHEMA_VERSION,
            suite_id: "c05-linear-axes".to_owned(),
            status: status.to_owned(),
            acceptance: "NOT_CLAIMED".to_owned(),
            generated_at: None,
            thresholds: ThresholdSummary {
                status: "PROPOSED_NOT_FROZEN".to_owned(),
                data_value: "exact_f64_bits_or_ulp_distance".to_owned(),
                data_tolerance_ulps: 0,
                geometry_px: 1e-6,
                geometry_unit: "px".to_owned(),
                label_text: "exact_string".to_owned(),
                rationale: "test fixture".to_owned(),
            },
            identity: IdentitySummary {
                oracle_scenes_sha256: None,
                candidate_scenes_sha256: None,
                oracle_matplotlib_version: None,
                oracle_backend: None,
                oracle_source_commit: None,
                oracle_source_describe: None,
                candidate_implementation: None,
                candidate_revision: None,
                checks: Vec::new(),
            },
            scenes: vec![SceneReport {
                id: "scene".to_owned(),
                status: status.to_owned(),
                diffs,
                max_geometry_error_px: 0.0,
                max_label_anchor_error_px: 0.0,
                issues: Vec::new(),
            }],
            summary: Summary::default(),
            issues,
        }
    }

    fn geometry_diff() -> Diff {
        Diff {
            scene_id: "scene".to_owned(),
            field: "x.ticks[0].segment_px".to_owned(),
            kind: "geometry_segment".to_owned(),
            unit: "px".to_owned(),
            oracle: json!([[0.0, 0.0], [0.0, 3.5]]),
            candidate: json!([[0.0, 0.0], [0.0, 2.52]]),
            abs_delta: Some(0.98),
            tolerance: Some(1e-6),
            ulp_delta: None,
            classification: "beyond_tolerance".to_owned(),
        }
    }

    #[test]
    fn structurally_valid_diff_fixture_blocks_negative() {
        let control = report("DIFF", vec![geometry_diff()], Vec::new());
        assert!(
            !control
                .issues
                .iter()
                .any(|issue| issue.severity == Severity::Error),
            "the fixture must stay structurally valid"
        );
        assert!(preflight(&control, 2).is_err());
    }

    #[test]
    fn clean_match_fixture_allows_negative() {
        let control = report("MATCH", Vec::new(), Vec::new());
        assert!(preflight(&control, 0).is_ok());
        assert!(Evidence::from_report(&control).entries.is_empty());
    }

    #[test]
    fn structural_failure_blocks_negative() {
        let control = report(
            "FAIL_STRUCTURE",
            Vec::new(),
            vec![Issue::error(
                "candidate_provenance_input",
                "candidate.identity.provenance.input_sha256",
                "capture mismatch",
            )],
        );
        assert!(preflight(&control, 4).is_err());
    }
}
