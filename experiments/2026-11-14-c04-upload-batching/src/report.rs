//! JSON report assembly.
//!
//! One document per run. Every number carries the arm and scene that produced
//! it, so a reader never has to guess whether a figure is CPU or GPU.

use serde::Serialize;

use crate::metrics::ArmSummary;

/// One arm on one scene.
#[derive(Debug, Clone, Serialize)]
pub struct SceneReport {
    pub scene: String,
    pub lines: usize,
    pub mode: String,
    pub layout: String,
    pub summary: ArmSummary,
}

/// Merge analysis for the U1 arm. Analysis only; nothing is executed.
#[derive(Debug, Clone, Serialize)]
pub struct MergeReport {
    pub scene: String,
    pub candidates: usize,
    pub merged_spans: u64,
    pub max_merge: usize,
    pub blocked_target: u64,
    pub blocked_dest_gap: u64,
    pub blocked_source_gap: u64,
    pub blocked_overlap: u64,
}

/// Whole run.
#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    pub product_head: String,
    pub upload_mod_sha256_prefix: String,
    pub adapter: String,
    pub warmup_frames: u64,
    pub timed_frames: u64,
    /// Device and buffer creation, outside the timed endpoints.
    pub setup_us: f64,
    pub scenes: Vec<SceneReport>,
    pub merges: Vec<MergeReport>,
    pub correctness: Vec<CorrectnessReport>,
    pub notes: Vec<String>,
}

/// One byte-equivalence check.
#[derive(Debug, Clone, Serialize)]
pub struct CorrectnessReport {
    pub scene: String,
    pub target: String,
    pub u0_vs_u2_equal: bool,
    pub differing_bytes: u64,
    pub compared_bytes: u64,
    pub first_difference: Option<u64>,
}

impl RunReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|error| {
            format!("{{\"error\":\"report serialization failed: {error}\"}}")
        })
    }
}
