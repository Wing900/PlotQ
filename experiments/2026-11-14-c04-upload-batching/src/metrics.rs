//! Counters and timing aggregation.
//!
//! Timing semantics are fixed here so the report cannot drift:
//! - `encode` covers staging fill and copy encoding;
//! - `submit` covers the `queue.submit` call only;
//! - `wait` covers the blocking completion poll;
//! - `total` covers the whole arm, including the three above.
//!
//! `wait` is a host-side block. It is not a GPU execution time and is never
//! reported as one. Device and resource creation happen once per scene, before
//! the measured frames, and are reported separately as `setup`.

use std::time::Duration;

use serde::Serialize;

use crate::upload::{Counters, Timings};

/// One measured frame.
#[derive(Debug, Clone, Serialize)]
pub struct FrameSample {
    pub frame: u64,
    pub plan_us: f64,
    pub encode_us: f64,
    pub finish_us: f64,
    pub submit_us: f64,
    pub wait_us: f64,
    pub total_us: f64,
    pub copies: u64,
    pub staged_bytes: u64,
    pub requested_bytes: u64,
    pub effective_bytes: u64,
    pub fill_bytes: u64,
    pub empty_writes: u64,
    pub slot_bytes: u64,
    pub fallback: bool,
}

impl FrameSample {
    pub fn new(frame: u64, timings: Timings, counters: Counters) -> Self {
        Self {
            frame,
            plan_us: micros(timings.plan),
            encode_us: micros(timings.encode),
            finish_us: micros(timings.finish),
            submit_us: micros(timings.submit),
            wait_us: micros(timings.wait),
            total_us: micros(timings.total),
            copies: counters.copies,
            staged_bytes: counters.staged_bytes,
            requested_bytes: counters.requested_bytes,
            effective_bytes: counters.effective_bytes,
            fill_bytes: counters.fill_bytes,
            empty_writes: counters.empty_writes,
            slot_bytes: counters.slot_bytes,
            fallback: counters.fallback,
        }
    }
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

/// Percentile of a sorted copy of `values`, nearest-rank.
pub fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let rank = ((p / 100.0) * sorted.len() as f64).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

/// Aggregated view of one arm on one scene.
#[derive(Debug, Clone, Serialize)]
pub struct ArmSummary {
    pub arm: String,
    pub frames: usize,
    pub plan_p50_us: f64,
    pub plan_p95_us: f64,
    pub finish_p50_us: f64,
    pub finish_p95_us: f64,
    pub encode_p50_us: f64,
    pub encode_p95_us: f64,
    pub submit_p50_us: f64,
    pub submit_p95_us: f64,
    pub wait_p50_us: f64,
    pub wait_p95_us: f64,
    pub total_p50_us: f64,
    pub total_p95_us: f64,
    pub copies_median: f64,
    pub staged_bytes_median: f64,
    pub requested_bytes: u64,
    pub effective_bytes: u64,
    pub fill_bytes: u64,
    pub fallback_frames: usize,
}

impl ArmSummary {
    pub fn build(arm: &str, samples: &[FrameSample]) -> Self {
        let col = |f: fn(&FrameSample) -> f64| -> Vec<f64> { samples.iter().map(f).collect() };
        let plan = col(|s| s.plan_us);
        let finish = col(|s| s.finish_us);
        let encode = col(|s| s.encode_us);
        let submit = col(|s| s.submit_us);
        let wait = col(|s| s.wait_us);
        let total = col(|s| s.total_us);
        let copies = col(|s| s.copies as f64);
        let staged = col(|s| s.staged_bytes as f64);
        Self {
            arm: arm.to_string(),
            frames: samples.len(),
            plan_p50_us: percentile(&plan, 50.0),
            plan_p95_us: percentile(&plan, 95.0),
            finish_p50_us: percentile(&finish, 50.0),
            finish_p95_us: percentile(&finish, 95.0),
            encode_p50_us: percentile(&encode, 50.0),
            encode_p95_us: percentile(&encode, 95.0),
            submit_p50_us: percentile(&submit, 50.0),
            submit_p95_us: percentile(&submit, 95.0),
            wait_p50_us: percentile(&wait, 50.0),
            wait_p95_us: percentile(&wait, 95.0),
            total_p50_us: percentile(&total, 50.0),
            total_p95_us: percentile(&total, 95.0),
            copies_median: percentile(&copies, 50.0),
            staged_bytes_median: percentile(&staged, 50.0),
            requested_bytes: samples.first().map(|s| s.requested_bytes).unwrap_or(0),
            effective_bytes: samples.first().map(|s| s.effective_bytes).unwrap_or(0),
            fill_bytes: samples.first().map(|s| s.fill_bytes).unwrap_or(0),
            fallback_frames: samples.iter().filter(|s| s.fallback).count(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_picks_nearest_rank() {
        let values = [1.0_f64, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(percentile(&values, 50.0), 3.0);
        assert_eq!(percentile(&values, 95.0), 5.0);
        assert_eq!(percentile(&[], 50.0), 0.0_f64);
    }
}
