//! Comparison report model. The report keeps semantic, textual and geometric
//! evidence separate and never claims acceptance.

use serde::Serialize;
use serde_json::Value;

use crate::model::Issue;

pub(crate) const REPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ComparisonReport {
    pub(crate) report_schema_version: u32,
    pub(crate) suite_id: String,
    pub(crate) status: String,
    pub(crate) acceptance: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) generated_at: Option<String>,
    pub(crate) thresholds: ThresholdSummary,
    pub(crate) identity: IdentitySummary,
    pub(crate) scenes: Vec<SceneReport>,
    pub(crate) summary: Summary,
    pub(crate) issues: Vec<Issue>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ThresholdSummary {
    pub(crate) status: String,
    pub(crate) data_value: String,
    pub(crate) data_tolerance_ulps: u64,
    pub(crate) geometry_px: f64,
    pub(crate) geometry_unit: String,
    pub(crate) label_text: String,
    pub(crate) rationale: String,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct IdentitySummary {
    pub(crate) oracle_scenes_sha256: Option<String>,
    pub(crate) candidate_scenes_sha256: Option<String>,
    pub(crate) oracle_matplotlib_version: Option<String>,
    pub(crate) oracle_backend: Option<String>,
    pub(crate) oracle_source_commit: Option<String>,
    pub(crate) oracle_source_describe: Option<String>,
    pub(crate) candidate_implementation: Option<String>,
    pub(crate) candidate_revision: Option<String>,
    pub(crate) checks: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct SceneReport {
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) diffs: Vec<Diff>,
    pub(crate) max_geometry_error_px: f64,
    pub(crate) max_label_anchor_error_px: f64,
    pub(crate) issues: Vec<Issue>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Diff {
    pub(crate) scene_id: String,
    pub(crate) field: String,
    pub(crate) kind: String,
    pub(crate) unit: String,
    pub(crate) oracle: Value,
    pub(crate) candidate: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) abs_delta: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) tolerance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ulp_delta: Option<u64>,
    pub(crate) classification: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Summary {
    pub(crate) scenes_total: usize,
    pub(crate) scenes_match: usize,
    pub(crate) scenes_diff: usize,
    pub(crate) scenes_structure_fail: usize,
    pub(crate) scenes_review_required: usize,
    pub(crate) scenes_not_run: usize,
    pub(crate) diffs_total: usize,
    pub(crate) max_geometry_error_px: f64,
}
