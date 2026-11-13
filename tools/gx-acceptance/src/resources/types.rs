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
    /// Number of drawable objects the spec must declare (paths plus lines).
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

fn default_create_close_iterations() -> u32 {
    2
}

/// Frozen probe input. Schema 1 is the historical closed-path spec; schema 2
/// adds Line2D, dash, capacity, remove/clear, multi-renderer and create/close
/// coverage.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeSpec {
    /// 1 for the historical closed-path sequence, 2 for the expanded matrix.
    pub schema_version: u32,
    /// Physical target width.
    pub width: u32,
    /// Physical target height.
    pub height: u32,
    /// Target DPI.
    pub dpi: f64,
    /// Churn rounds.
    pub rounds: u32,
    /// Data-space view `[x0, x1, y0, y1]`.
    pub view: [f64; 4],
    /// Cap style shared by the main draw sequence.
    pub cap: String,
    /// Join style shared by the main draw sequence.
    pub join: String,
    /// Stroke width in points.
    pub width_points: f64,
    /// Closed/curve paths drawn in the main sequence.
    #[serde(default)]
    pub paths: Vec<SpecPath>,
    /// Same-shape replacement paths for the update phase.
    #[serde(default)]
    pub paths_alt: Vec<SpecPath>,
    /// Line2D inputs drawn in the main sequence.
    #[serde(default)]
    pub lines: Vec<SpecLine>,
    /// Same-length replacement lines for the update phase.
    #[serde(default)]
    pub lines_alt: Vec<SpecLine>,
    /// Renderer create/draw/drop repeats in the lifecycle scenario.
    #[serde(default = "default_create_close_iterations")]
    pub create_close_iterations: u32,
}

/// One closed or mixed path input.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecPath {
    /// Unique path id within the spec.
    pub id: u64,
    /// Screen-space flattening tolerance in pixels.
    pub tolerance_px: f64,
    /// Ordered path commands starting with `move`.
    pub commands: Vec<SpecCommand>,
}

/// One path command. Points are finite data-space coordinates.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecCommand {
    /// `move`, `line`, `curve` or `close`.
    pub code: String,
    /// `move`/`line`: one point; `curve`: three points; `close`: none.
    pub points: Vec<[f64; 2]>,
}

/// One Line2D input.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecLine {
    /// Unique line id within the spec.
    pub id: u64,
    /// Interleaved f64 points.
    pub points: Vec<[f64; 2]>,
    /// Optional dash pattern for this line.
    #[serde(default)]
    pub dash: Option<SpecDash>,
}

/// Validated dash request, stored in points.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecDash {
    /// Alternating on/off lengths in points.
    pub pattern: Vec<f64>,
    /// Pattern offset in points.
    #[serde(default)]
    pub offset: f64,
    /// Dash-specific cap style.
    #[serde(default = "default_dash_cap")]
    pub cap: String,
    /// Dash-specific join style.
    #[serde(default = "default_dash_join")]
    pub join: String,
    /// Finite miter ratio, at least 1.
    #[serde(default = "default_miter_limit")]
    pub miter_limit: f32,
}

fn default_dash_cap() -> String {
    "butt".into()
}

fn default_dash_join() -> String {
    "miter".into()
}

fn default_miter_limit() -> f32 {
    4.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// Production-time identities written by the probe, never by a later seal.
    #[serde(default)]
    pub provenance: Option<Provenance>,
    /// Expanded lifecycle scenarios. Empty for schema 1.
    #[serde(default)]
    pub scenarios: Vec<ScenarioRecord>,
    /// Explicit limitations of the recorded counters.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Identities captured when the result file is created.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    /// Standard bytes the harness evaluated.
    pub standard_sha256: String,
    /// Source inventory the harness resolved before execution.
    pub source_sha256: String,
    /// Exact probe spec bytes consumed by this run.
    pub spec_sha256: String,
    /// Dependency lockfile used to build the probe.
    pub lock_sha256: String,
    /// Hash of the running probe executable.
    pub program_sha256: String,
    /// Creation time in seconds since the Unix epoch.
    pub produced_unix_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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
    /// Resident Line2D entries after this phase.
    #[serde(default)]
    pub resident_lines: u32,
    /// Line2D entries that produced a draw.
    #[serde(default)]
    pub line_count: u32,
    /// Compact point count across drawn lines.
    #[serde(default)]
    pub point_count: u32,
    /// Source line points scanned by this prepare call.
    #[serde(default)]
    pub data_point_scans: u64,
    /// Dash lines that produced a draw.
    #[serde(default)]
    pub dash_line_count: u32,
    /// Conservative generated dash-vertex capacity.
    #[serde(default)]
    pub dash_vertex_bound: u64,
    /// Dash run/pattern/uniform/args bytes written by this prepare call.
    #[serde(default)]
    pub dash_upload_bytes: u64,
    /// Points scanned by the GPU dash phase pass.
    #[serde(default)]
    pub dash_scan_points: u64,
    /// GPU dash tessellation passes encoded by this prepare call.
    #[serde(default)]
    pub dash_tessellations: u32,
}

impl Phase {
    pub(super) fn uploads(&self) -> u64 {
        self.curve_command_upload_bytes
            .saturating_add(self.curve_bound_upload_bytes)
            .saturating_add(self.curve_cap_upload_bytes)
            .saturating_add(self.point_upload_bytes)
            .saturating_add(self.run_id_upload_bytes)
            .saturating_add(self.uniform_upload_bytes)
            .saturating_add(self.dash_upload_bytes)
    }
}

/// One named lifecycle scenario and its ordered observations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioRecord {
    /// Stable scenario identifier from [`REQUIRED_SCENARIOS`].
    pub id: String,
    /// Drawable objects the scenario exercised.
    pub object_count: u32,
    /// Ordered observations; actions are scenario-specific and checked.
    pub steps: Vec<ScenarioStep>,
}

/// One observable scenario step.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioStep {
    /// Action name such as `cold`, `steady`, `update`, `grow`, `remove`.
    pub action: String,
    /// Resident line and path entries after the step.
    pub resident: u32,
    /// Buffers or bind groups created by this step's prepare call.
    pub buffer_creations: u32,
    /// Draw calls encoded by this step.
    pub draw_calls: u32,
    /// Point bytes uploaded by this step.
    pub point_upload_bytes: u64,
    /// Source points scanned by this step.
    pub data_point_scans: u64,
    /// Curve flatten expansions encoded by this step.
    pub curve_expansions: u32,
    /// Dash tessellation passes encoded by this step.
    pub dash_tessellations: u32,
    /// Dash bytes uploaded by this step.
    pub dash_upload_bytes: u64,
    /// Process working set sampled at this step, when sampled.
    #[serde(default)]
    pub rss_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Churn {
    pub creations_per_round: Vec<u64>,
    pub resident_after_clear: Vec<u64>,
    pub working_set_before_bytes: u64,
    pub working_set_after_bytes: u64,
    pub working_set_growth_bytes: u64,
    pub peak_rss_bytes: u64,
}

/// Envelope written next to a result after a successful probe execution.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub schema_version: u32,
    pub standard_sha256: String,
    pub source_sha256: String,
    pub spec_sha256: String,
    pub result_sha256: String,
    /// Probe executable hash recorded at execution time.
    #[serde(default)]
    pub program_sha256: Option<String>,
    /// Lockfile hash recorded at execution time.
    #[serde(default)]
    pub lock_sha256: Option<String>,
    /// Result creation time from the probe's provenance block.
    #[serde(default)]
    pub produced_unix_seconds: Option<u64>,
}

/// Phase identifiers the probe must emit, in order.
pub const PHASES: [&str; 5] = [
    "cold",
    "steady_redraw",
    "update",
    "empty_after_release",
    "rebuild_after_release",
];

/// Lifecycle scenarios a schema-2 run must record exactly once.
pub const REQUIRED_SCENARIOS: [&str; 7] = [
    "line2d",
    "dash",
    "curve_close",
    "capacity",
    "remove_clear",
    "multi_renderer",
    "create_close",
];
