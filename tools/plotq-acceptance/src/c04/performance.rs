//! Re-derive C04 paired timing and reject asymmetrical work or readback.
use super::profile::Profile;
use crate::{Result, Status, workspace_path};
use serde_json::Value;
use std::{fs, path::Path};
fn number(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .ok_or_else(|| "invalid positive C04 timing".into())
}
fn samples(value: &Value) -> Result<Vec<u64>> {
    let mut samples = value["samples_ns"]
        .as_array()
        .ok_or("C04 samples missing")?
        .iter()
        .map(|v| v.as_u64().filter(|v| *v > 0).ok_or("invalid C04 sample"))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    if samples.is_empty() || value["measured_frames"].as_u64() != Some(samples.len() as u64) {
        return Err("C04 sample count differs".into());
    }
    samples.sort_unstable();
    Ok(samples)
}
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}
pub(super) fn inspect(evidence: &Path, profile: &Profile) -> Result<(Status, Vec<String>)> {
    let dir = evidence.join("performance");
    let report: Value = serde_json::from_slice(&fs::read(dir.join("performance.json"))?)?;
    if report["endpoint"] != "update_and_draw_to_render_target_completion" {
        return Err("C04 endpoint differs".into());
    }
    let workloads = report["workloads"]
        .as_array()
        .ok_or("C04 workload inventory missing")?;
    if workloads.len() != profile.timing_inputs.len() {
        return Err("C04 workload inventory differs".into());
    }
    let mut details = Vec::new();
    for (workload, input) in workloads.iter().zip(&profile.timing_inputs) {
        if workload["input_sha256"] != input.sha256 {
            return Err("C04 timing input differs".into());
        }
        let rounds = workload["rounds"].as_array().ok_or("C04 rounds missing")?;
        if rounds.len() < profile.min_paired_rounds {
            return Err("C04 paired rounds incomplete".into());
        }
        let mut speedups = Vec::new();
        let mut tails = Vec::new();
        let mut peak = 0;
        let mut improved = 0;
        for (index, round) in rounds.iter().enumerate() {
            let mut raw = Vec::new();
            for side in ["baseline", "candidate"] {
                let file = round[side]["file"]
                    .as_str()
                    .ok_or("C04 raw timing path missing")?;
                let record: Value =
                    serde_json::from_slice(&fs::read(workspace_path(&dir, file)?)?)?;
                if record["endpoint"] != report["endpoint"]
                    || record["input_sha256"] != input.sha256
                    || record["pixel_readback_bytes"] != 0
                    || record["readback_calls"] != 0
                {
                    return Err("C04 raw endpoint/input/readback differs".into());
                }
                if side == "candidate" && record["source_identity"]["verified"] != "unchanged" {
                    return Err("C04 timing source changed".into());
                }
                raw.push(record);
            }
            let expected = if index % 2 == 0 {
                serde_json::json!(["baseline", "candidate"])
            } else {
                serde_json::json!(["candidate", "baseline"])
            };
            if round["order"] != expected {
                return Err("C04 pairs are not alternating".into());
            }
            if raw[0]["change_mask"].is_null()
                || raw[0]["change_mask"] != raw[1]["change_mask"]
                || raw[0]["update_counts"].is_null()
                || raw[0]["update_counts"] != raw[1]["update_counts"]
            {
                return Err("C04 update actions are asymmetric".into());
            }
            let a = samples(&raw[0])?;
            let b = samples(&raw[1])?;
            if a.len() != b.len()
                || raw[0]["update_counts"].as_array().map(Vec::len) != Some(a.len())
            {
                return Err("C04 per-frame updates incomplete".into());
            }
            if let Some(hash) = &profile.baseline_sha256
                && raw[0]["identity"]["agg_sha256"] != *hash
            {
                return Err("C04 approved Agg baseline differs".into());
            }
            let ratio = a[a.len() / 2] as f64 / b[b.len() / 2] as f64;
            improved += usize::from(ratio > 1.0);
            speedups.push(ratio);
            tails.push(
                b[(b.len() * 95).div_ceil(100) - 1] as f64
                    / a[(a.len() * 95).div_ceil(100) - 1] as f64,
            );
            peak = peak.max(raw[1]["peak_rss_bytes"].as_u64().ok_or("C04 RSS missing")?);
        }
        let speedup = median(&mut speedups);
        let tail = median(&mut tails);
        number(&serde_json::json!(speedup))?;
        if let Some(l) = &profile.performance_limits
            && (speedup < l.min_speedup || tail > l.max_p95_ratio || peak > l.max_rss_bytes)
        {
            return Err("C04 timing or memory exceeds approved budget".into());
        }
        details.push(format!("{}: paired p50 speedup {speedup:.4}, p95 candidate/reference {tail:.4}, improved {improved}/{}; peak RSS {peak}",workload["id"],rounds.len()));
    }
    let status = if profile.performance_limits.is_some() {
        Status::Pass
    } else {
        details.push("C04 timing baseline and budgets are not approved".into());
        Status::ReviewRequired
    };
    Ok((status, details))
}
