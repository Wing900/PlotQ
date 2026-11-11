//! Evaluate paired frame measurements against a versioned performance budget.

use std::{collections::HashSet, fs, path::Path};

use serde::Deserialize;

use crate::{
    Result, Status,
    standard::{PerformanceStandard, safe_id, valid_sha256},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    schema_version: u32,
    standard_sha256: String,
    source_sha256: String,
    baseline_sha256: String,
    environment_sha256: String,
    endpoint: String,
    workloads: Vec<Workload>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Workload {
    id: String,
    input_sha256: String,
    rounds: Vec<Round>,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Order {
    BaselineFirst,
    CandidateFirst,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Round {
    id: String,
    order: Order,
    baseline_ns: Vec<u64>,
    candidate_ns: Vec<u64>,
    candidate_peak_rss_bytes: u64,
}

fn percentiles(samples: &[u64], expected: usize) -> Result<(f64, f64)> {
    if samples.len() != expected || samples.contains(&0) {
        return Err("invalid measured frame count or zero frame duration".into());
    }
    let mut ordered = samples.to_vec();
    ordered.sort_unstable();
    let mid = ordered.len() / 2;
    let p50 = if ordered.len().is_multiple_of(2) {
        (ordered[mid - 1] as f64 + ordered[mid] as f64) / 2.0
    } else {
        ordered[mid] as f64
    };
    let p95 = ordered[ordered.len() - ordered.len() / 20 - 1] as f64;
    Ok((p50, p95))
}

pub(crate) fn evaluate(
    directory: &Path,
    standard: &PerformanceStandard,
    standard_hash: &str,
    source_hash: &str,
) -> (Status, Vec<String>) {
    let path = directory.join("performance.json");
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (
                Status::NotRun,
                vec!["Missing performance.json with paired frame measurements".into()],
            );
        }
        Err(error) => {
            return (
                Status::Fail,
                vec![format!("Cannot read performance evidence: {error}")],
            );
        }
    };
    match assess(directory, &bytes, standard, standard_hash, source_hash) {
        Ok(outcome) => outcome,
        Err(error) => (
            Status::Fail,
            vec![format!("Invalid performance evidence: {error}")],
        ),
    }
}

fn assess(
    directory: &Path,
    bytes: &[u8],
    standard: &PerformanceStandard,
    standard_hash: &str,
    source_hash: &str,
) -> Result<(Status, Vec<String>)> {
    let evidence: Evidence = serde_json::from_slice(bytes)?;
    if evidence.schema_version != 1
        || evidence.endpoint != "update_and_draw_to_completion"
        || !valid_sha256(&evidence.environment_sha256)
        || !valid_sha256(&evidence.baseline_sha256)
        || !valid_sha256(&evidence.standard_sha256)
        || !valid_sha256(&evidence.source_sha256)
    {
        return Err("unsupported schema, endpoint or malformed identity".into());
    }
    if evidence.standard_sha256 != standard_hash || evidence.source_sha256 != source_hash {
        return Ok((
            Status::NotRun,
            vec!["Measurements belong to a different standard or source version".into()],
        ));
    }
    if crate::sha256(&directory.join("performance-environment.json"))?
        != evidence.environment_sha256
        || crate::sha256(&directory.join("performance-baseline.json"))? != evidence.baseline_sha256
    {
        return Err("environment or baseline evidence hash mismatch".into());
    }
    let budgets_ready = standard.baseline_sha256.is_some()
        && standard.min_speedup.is_some()
        && standard.max_small_case_p95_regression_fraction.is_some()
        && standard.max_memory_bytes.is_some();
    if !standard.workloads.iter().any(|workload| workload.small)
        || !standard.workloads.iter().any(|workload| !workload.small)
    {
        return Ok((
            Status::ReviewRequired,
            vec![
                "Freeze both small-chart and target workloads before evaluating performance".into(),
            ],
        ));
    }
    if standard
        .baseline_sha256
        .as_ref()
        .is_some_and(|baseline| baseline != &evidence.baseline_sha256)
        || evidence.workloads.len() != standard.workloads.len()
    {
        return Err("reference identity or workload inventory mismatch".into());
    }
    let mut details = Vec::new();
    if !budgets_ready {
        details.push("Baseline identity or performance budgets are still pending".into());
    }
    let mut passed = true;
    for spec in &standard.workloads {
        let mut matching = evidence
            .workloads
            .iter()
            .filter(|workload| workload.id == spec.id);
        let workload = matching
            .next()
            .ok_or_else(|| format!("missing workload {}", spec.id))?;
        if matching.next().is_some() || workload.input_sha256 != spec.input_sha256 {
            return Err(format!("duplicate workload or input hash mismatch: {}", spec.id).into());
        }
        if workload.rounds.len() < standard.min_paired_rounds
            || !workload
                .rounds
                .iter()
                .any(|round| round.order == Order::BaselineFirst)
            || !workload
                .rounds
                .iter()
                .any(|round| round.order == Order::CandidateFirst)
        {
            return Err(format!(
                "insufficient paired rounds or missing execution order: {}",
                spec.id
            )
            .into());
        }
        let mut ids = HashSet::new();
        let mut min_speedup = f64::INFINITY;
        let mut max_p95_ratio = 0.0_f64;
        let mut peak_rss = 0;
        for round in &workload.rounds {
            if !safe_id(&round.id) || !ids.insert(&round.id) || round.candidate_peak_rss_bytes == 0
            {
                return Err(format!("invalid round ID or peak RSS: {}", spec.id).into());
            }
            let (baseline_p50, baseline_p95) =
                percentiles(&round.baseline_ns, spec.frames_per_round)?;
            let (candidate_p50, candidate_p95) =
                percentiles(&round.candidate_ns, spec.frames_per_round)?;
            min_speedup = min_speedup.min(baseline_p50 / candidate_p50);
            max_p95_ratio = max_p95_ratio.max(candidate_p95 / baseline_p95);
            peak_rss = peak_rss.max(round.candidate_peak_rss_bytes);
        }
        let latency_ok = if spec.small {
            standard
                .max_small_case_p95_regression_fraction
                .is_none_or(|limit| max_p95_ratio <= 1.0 + limit)
        } else {
            standard
                .min_speedup
                .is_none_or(|limit| min_speedup >= limit)
        };
        let memory_ok = standard
            .max_memory_bytes
            .is_none_or(|limit| peak_rss <= limit);
        passed &= latency_ok && memory_ok;
        details.push(format!(
            "{}: {} pairs, lowest p50 speedup {min_speedup:.4}x, worst p95 change {:+.2}%, peak RSS {peak_rss} bytes, {}",
            spec.id,
            workload.rounds.len(),
            100.0 * (max_p95_ratio - 1.0),
            if !latency_ok || !memory_ok {
                "FAIL"
            } else if budgets_ready {
                "PASS"
            } else {
                "REVIEW_REQUIRED"
            }
        ));
    }
    let status = if !passed {
        Status::Fail
    } else if budgets_ready {
        Status::Pass
    } else {
        Status::ReviewRequired
    };
    Ok((status, details))
}
