//! Resource probe schemas, budgets and recorded phase data.
use serde::{Deserialize, Serialize};

/// Gate outcome, mapped by the caller onto the acceptance `Status` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Every invariant holds and every frozen budget is met.
    Pass,
    /// A hard lifecycle invariant or a frozen budget was violated.
    Fail,
    /// Evidence is complete but a budget is still pending approval.
    ReviewRequired,
    /// Evidence for the current source, standard or spec is missing.
    NotRun,
}

impl Verdict {
    /// Stable lower-case identifier used in details and in the handoff docs.
    pub fn id(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::ReviewRequired => "REVIEW_REQUIRED",
            Self::NotRun => "NOT_RUN",
        }
    }
}

/// Frozen probe identity: what to run and which bytes the run must consume.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrozenProbe {
    /// SHA-256 of the exact spec bytes; any edit requires a new profile.
    pub spec_sha256: String,
    /// Number of paths the spec must declare.
    pub path_count: u32,
    /// Churn rounds the spec must declare.
    pub rounds: u32,
}

/// Pending or approved resource budgets. `None` never becomes a default.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceBudget {
    /// Maximum peak resident set size of the probe process, in bytes.
    pub max_peak_rss_bytes: Option<u64>,
    /// Maximum working-set growth across the churn loop, in bytes.
    pub max_churn_growth_bytes: Option<u64>,
}

impl ResourceBudget {
    /// Whether every declared budget is frozen.
    pub fn ready(self) -> bool {
        self.max_peak_rss_bytes.is_some() && self.max_churn_growth_bytes.is_some()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeSpec {
    pub schema_version: u32,
    pub width: u32,
    pub height: u32,
    pub dpi: f64,
    pub rounds: u32,
    pub view: [f64; 4],
    pub cap: String,
    pub join: String,
    pub width_points: f64,
    pub paths: Vec<SpecPath>,
    pub paths_alt: Vec<SpecPath>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecPath {
    pub id: u64,
    pub tolerance_px: f64,
    pub commands: Vec<SpecCommand>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecCommand {
    pub code: String,
    pub points: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeResult {
    pub schema_version: u32,
    pub spec_sha256: String,
    pub identity: Identity,
    pub path_count: u32,
    pub rounds: u32,
    pub phases: Vec<Phase>,
    pub release: Vec<Option<String>>,
    pub churn: Churn,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub adapter: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub format: String,
    pub sample_count: u32,
    pub release: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub id: String,
    pub resident_paths: u32,
    pub buffer_creations: u32,
    pub draw_calls: u32,
    pub curve_count: u32,
    pub curve_command_count: u32,
    pub curve_point_capacity: u32,
    pub curve_run_count: u32,
    pub curve_command_upload_bytes: u64,
    pub curve_bound_upload_bytes: u64,
    pub curve_cap_upload_bytes: u64,
    pub curve_expansions: u32,
    pub curve_scanned_commands: u64,
    pub point_upload_bytes: u64,
    pub run_id_upload_bytes: u64,
    pub uniform_upload_bytes: u64,
}

impl Phase {
    pub(super) fn uploads(&self) -> u64 {
        self.curve_command_upload_bytes
            .saturating_add(self.curve_bound_upload_bytes)
            .saturating_add(self.curve_cap_upload_bytes)
            .saturating_add(self.point_upload_bytes)
            .saturating_add(self.run_id_upload_bytes)
            .saturating_add(self.uniform_upload_bytes)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Churn {
    pub creations_per_round: Vec<u64>,
    pub resident_after_clear: Vec<u64>,
    pub working_set_before_bytes: u64,
    pub working_set_after_bytes: u64,
    pub working_set_growth_bytes: u64,
    pub peak_rss_bytes: u64,
}

/// Envelope written by the harness after a successful probe execution.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub schema_version: u32,
    pub standard_sha256: String,
    pub source_sha256: String,
    pub spec_sha256: String,
    pub result_sha256: String,
}

/// Phase identifiers the probe must emit, in order.
pub const PHASES: [&str; 5] = [
    "cold",
    "steady_redraw",
    "update",
    "empty_after_release",
    "rebuild_after_release",
];
