use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

use crate::resources::{FrozenProbe, ResourceBudget};

/// Gate families doubled by the frozen MSAA4 double-gate block.
pub const DOUBLE_GATE_IDS: [&str; 2] = ["semantic", "aa"];

/// Supported gate families. Unknown names are configuration errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gate {
    /// Explicit library/build/style checks.
    Engineering,
    /// Formal semantic regression execution.
    Semantics,
    /// Official image and critical-region comparison.
    Image,
    /// Resource lifecycle and budget evidence.
    Resources,
    /// Paired performance measurements.
    Performance,
}

impl Gate {
    /// Stable lower-case report identifier.
    pub fn id(self) -> &'static str {
        match self {
            Self::Engineering => "engineering",
            Self::Semantics => "semantics",
            Self::Image => "image",
            Self::Resources => "resources",
            Self::Performance => "performance",
        }
    }
}

/// Frozen image thresholds; null remains pending, never an invented default.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageThresholds {
    /// Maximum original 8-bit RGB MAE.
    pub max_rgb_mae: Option<f64>,
    /// Maximum original 8-bit RGB RMSE.
    pub max_rgb_rmse: Option<f64>,
    /// Maximum fraction of differing pixels.
    pub max_changed_pixel_fraction: Option<f64>,
    /// Maximum foreground bounding-box edge displacement in pixels.
    pub max_bbox_edge_difference_px: Option<f64>,
    /// Minimum block SSIM, independently recomputed from decoded image pixels.
    pub min_ssim: Option<f64>,
}

/// Explicit performance endpoint identifiers.
pub const ENDPOINT_READBACK: &str = "update_and_draw_to_completion";
/// Render-target completion endpoint; no CPU pixel readback.
pub const ENDPOINT_RENDER_COMPLETION: &str = "update_and_draw_to_render_target_completion";

/// Frozen MSAA4 double-gate (semantic + AA-band) configuration.
///
/// The semantic and AA-band gates were calibrated by the ordered-final-a
/// experiment against a matplotlib/Agg reference. This block freezes that
/// calibration: the scene and evidence identities, every threshold constant and
/// every synthetic negative case with the gate that must catch it. Evaluating
/// this gate reads the recorded evidence and re-checks identities; it never
/// re-executes the experiment, the gate scripts or any GPU work.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoubleGateStandard {
    /// Schema of this block; must equal 1.
    pub schema_version: u32,
    /// Workspace-relative frozen scene input below the A experiment.
    pub scenes_file: String,
    /// SHA-256 of the exact scene-file bytes.
    pub scenes_sha256: String,
    /// Workspace-relative run manifest to verify.
    pub manifest: String,
    /// SHA-256 of the exact manifest bytes.
    pub manifest_sha256: String,
    /// Workspace-relative recorded semantic+AA gate results.
    pub gates: String,
    /// SHA-256 of the exact gates-results bytes.
    pub gates_sha256: String,
    /// Workspace-relative recorded metrics evidence.
    pub metrics: String,
    /// SHA-256 of the exact metrics bytes.
    pub metrics_sha256: String,
    /// Workspace-relative recorded threshold calibration.
    pub calibration: String,
    /// SHA-256 of the exact calibration bytes.
    pub calibration_sha256: String,
    /// Gate scripts whose content produced the recorded verdicts, with the
    /// SHA-256 of their exact bytes. The evaluator refuses a calibration whose
    /// scripts drifted, because the thresholds only mean what these bytes
    /// mean.
    pub scripts: Vec<ScriptIdentity>,
    /// Semantic-gate constants, frozen verbatim from the experiment.
    pub semantic: SemanticGateConstants,
    /// AA-band gate constants, frozen verbatim from the experiment.
    pub aa: AaGateConstants,
    /// Every synthetic defect with the gate that must catch it.
    pub negatives: Vec<ExpectedNegative>,
    /// Families (scene groups) the frozen scenes belong to.
    pub families: Vec<String>,
    /// Aggregated honest maxima per family, as calibrated.
    pub honest_maxima: Vec<FamilyHonestMaximum>,
}

/// One frozen gate-script identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptIdentity {
    /// Workspace-relative script path.
    pub path: String,
    /// SHA-256 of the exact script bytes.
    pub sha256: String,
    /// Constants frozen out of this script, as `[name, value]` pairs the
    /// evaluator re-extracts and compares to [`SemanticGateConstants`] and
    /// [`AaGateConstants`]. A constant the extractor cannot find is an error,
    /// so a renamed constant cannot silently drop out of the freeze.
    pub constants: Vec<(String, serde_json::Value)>,
}

/// Frozen semantic-gate threshold constants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticGateConstants {
    /// Foreground bbox edge displacement tolerance, pixels.
    pub bbox_tolerance: i64,
    /// Accepted foreground area ratio range, minimum.
    pub area_ratio_min: f64,
    /// Accepted foreground area ratio range, maximum.
    pub area_ratio_max: f64,
    /// Dash phase displacement tolerance, pixels.
    pub dash_phase_tolerance: i64,
    /// Dash run-count tolerance.
    pub dash_run_count_tolerance: i64,
    /// Round-cap radius tolerance, pixels.
    pub cap_radius_tolerance: f64,
    /// Self-overlap alpha accumulation tolerance.
    pub self_overlap_alpha_tolerance: i64,
    /// Maximum ink allowed outside a clip region.
    pub clip_outside_max_ink: i64,
    /// Interior colour deviation tolerance.
    pub interior_color_tolerance: i64,
    /// Mask mismatch ratio limit.
    pub mask_mismatch_ratio: f64,
    /// Colour-vertex mismatch ratio limit.
    pub color_mismatch_ratio: f64,
    /// Colour delta considered a mismatch.
    pub color_delta: i64,
    /// Colour-orphan pixel limit.
    pub color_orphan_limit: i64,
    /// Colour-orphan share limit.
    pub color_orphan_share: f64,
    /// Stroke mean colour deviation limit.
    pub stroke_color_mean: f64,
    /// Stroke mean alpha deviation limit.
    pub stroke_alpha_mean: f64,
    /// Stroke colour outlier pixel-share limit.
    pub stroke_color_ratio: f64,
}

/// Frozen AA-band gate constants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AaGateConstants {
    /// Channel delta that counts as a strong outside-band difference.
    pub strong_delta: i64,
    /// Per-family budget table, keyed by family name.
    pub family_budgets: Vec<FamilyBudget>,
}

/// One family's frozen AA-band budget.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyBudget {
    /// Family name, matching the calibration families.
    pub family: String,
    /// Boundary-band alpha MAE ceiling.
    pub alpha_mae: f64,
    /// Maximum strongly-differing pixels outside the band.
    pub outside_strong: i64,
    /// Foreground area-ratio ceiling.
    pub area_ratio: f64,
}

/// One synthetic defect a frozen double gate must catch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectedNegative {
    /// Scene the defect is applied to.
    pub scene: String,
    /// Family the scene belongs to.
    pub family: String,
    /// Defect identifier (`shift` / `alpha` / others).
    pub defect: String,
    /// Whether the defect changes the reference image at all.
    pub applicable: bool,
    /// Gate expected to catch it: `semantic`, `aa` or `both`.
    pub expected_catch: String,
}

/// One family's calibrated honest maxima under the frozen budgets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FamilyHonestMaximum {
    /// Family name.
    pub family: String,
    /// Worst honest boundary-band alpha MAE observed during calibration.
    pub band_alpha_mae: f64,
    /// Worst honest foreground area ratio observed.
    pub area_ratio: f64,
    /// Worst honest strong-difference pixel count outside the band.
    pub outside_strong: i64,
}

fn default_performance_endpoint() -> String {
    ENDPOINT_READBACK.to_string()
}

/// Frozen performance objectives; execution remains a separate permission.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerformanceStandard {
    /// Exact wall-clock endpoint. Missing in the historical v1 standard means
    /// the CPU-readable-RGBA endpoint.
    #[serde(default = "default_performance_endpoint")]
    pub endpoint: String,
    /// Required independent paired rounds.
    pub min_paired_rounds: usize,
    /// Pending until an explicit speed target is approved.
    pub min_speedup: Option<f64>,
    /// Allowed small-scene p95 regression fraction.
    pub max_small_case_p95_regression_fraction: Option<f64>,
    /// Maximum candidate process peak resident bytes.
    pub max_memory_bytes: Option<u64>,
    /// SHA-256 of the frozen reference build identity.
    pub baseline_sha256: Option<String>,
    /// Complete inventory of benchmark workloads.
    #[serde(default)]
    pub workloads: Vec<PerformanceWorkload>,
}

/// One frozen input sequence and its performance role.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerformanceWorkload {
    /// Unique workload identifier.
    pub id: String,
    /// Hash of the complete workload specification, including frame sequence.
    pub input_sha256: String,
    /// Workspace-relative input for the built-in stroke timing worker.
    pub input_path: Option<String>,
    /// Number of measured frames per side of each pair, excluding warmup.
    pub frames_per_round: usize,
    /// Whether the workload is subject to the small-chart tail budget.
    pub small: bool,
}

pub(crate) fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A predeclared critical pixel region, right/bottom exclusive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Roi {
    /// Unique region name within its case.
    pub name: String,
    /// Left, top, right, bottom bounds in original pixels.
    pub bounds: [u32; 4],
    /// Either empty (no foreground) or compare.
    pub invariant: String,
}

/// One fixed official/candidate input identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseStandard {
    /// Safe case directory name.
    pub id: String,
    /// SHA-256 of exact input.json bytes.
    pub input_sha256: String,
    /// Actual image width.
    pub width: u32,
    /// Actual image height.
    pub height: u32,
    /// Actual image DPI.
    pub dpi: f64,
    /// Predeclared critical regions.
    pub rois: Vec<Roi>,
}

/// Frozen resource-probe identity and budgets.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceStandard {
    /// Workspace-relative probe specification below the fixed probe spec root.
    pub spec: String,
    /// Evidence-directory-relative probe result.
    pub result: String,
    /// Evidence-directory-relative harness envelope.
    pub envelope: String,
    /// Frozen probe identity.
    pub probe: FrozenProbe,
    /// Pending or approved budgets.
    pub budget: ResourceBudget,
    /// Bounded probe timeout in seconds; `None` uses the fixed default.
    #[serde(default)]
    pub timeout_seconds: Option<u64>,
}

/// Version-one acceptance configuration; unknown keys are rejected recursively.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Standard {
    /// Must equal 1.
    pub schema_version: u32,
    /// Stable versioned standard identifier.
    pub id: String,
    /// Explicit capability boundary, printed in every report.
    pub scope: String,
    /// Nonempty set of required gates.
    pub required_gates: Vec<Gate>,
    /// Workspace-relative frozen inputs, never a historical output directory.
    pub fixture_root: Option<String>,
    /// Initial supported image producer: wgpu.
    pub expected_renderer: Option<String>,
    /// Workspace-relative independent approval manifest, if available.
    pub baseline_manifest: Option<String>,
    /// Threshold calibration alone never approves a baseline.
    pub thresholds_calibrated: bool,
    /// Pending or explicitly calibrated image cutoffs.
    pub image_thresholds: ImageThresholds,
    /// Pending or approved performance objectives.
    pub performance: PerformanceStandard,
    /// Optional frozen resource probe; absent means the gate stays NOT_RUN.
    pub resources: Option<ResourceStandard>,
    /// Optional frozen MSAA4 double-gate block; absent keeps its gates NOT_RUN.
    /// Additive in schema 1: profiles without the key keep validating as before.
    pub double_gate: Option<DoubleGateStandard>,
    /// Exact image case inventory.
    pub cases: Vec<CaseStandard>,
}

/// Resolve only workspace-relative paths, rejecting traversal and absolute paths.
pub fn workspace_path(root: &Path, value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    if value.trim().is_empty()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return Err(format!("path must stay relative to workspace: {value}").into());
    }
    Ok(root.join(path))
}

/// Permit only an ASCII directory identifier, excluding traversal and separators.
pub fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

impl Standard {
    /// Parse and validate a standard without executing any tool or gate.
    pub fn load(path: &Path) -> Result<Self> {
        let standard: Self = serde_json::from_slice(&fs::read(path)?)?;
        standard.validate()?;
        Ok(standard)
    }

    /// Enforce schema, finite thresholds, case identities and nonempty gate scope.
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 || !safe_id(&self.id) || self.scope.trim().is_empty() {
            return Err("invalid schema version, standard id or empty scope".into());
        }
        let unique: HashSet<_> = self.required_gates.iter().collect();
        if unique.is_empty() || unique.len() != self.required_gates.len() {
            return Err("required_gates must be nonempty and contain no duplicates".into());
        }
        if self.required_gates.contains(&Gate::Image)
            && (self.cases.is_empty()
                || self.fixture_root.is_none()
                || self.expected_renderer.as_deref() != Some("wgpu"))
        {
            return Err(
                "image gate requires frozen cases, fixture_root and expected_renderer=wgpu".into(),
            );
        }
        for path in [&self.fixture_root, &self.baseline_manifest]
            .into_iter()
            .flatten()
        {
            workspace_path(Path::new("."), path)?;
        }
        if let Some(resource) = &self.resources {
            workspace_path(Path::new("."), &resource.spec)?;
            workspace_path(Path::new("."), &resource.result)?;
            workspace_path(Path::new("."), &resource.envelope)?;
            if !resource
                .spec
                .starts_with(crate::resources::PROBE_SPEC_PREFIX)
            {
                return Err(format!(
                    "resource spec must live below {}",
                    crate::resources::PROBE_SPEC_PREFIX
                )
                .into());
            }
            if !valid_sha256(&resource.probe.spec_sha256)
                || !(1..=32).contains(&resource.probe.path_count)
                || !(2..=32).contains(&resource.probe.rounds)
                || resource.budget.max_peak_rss_bytes == Some(0)
            {
                return Err("invalid resource probe identity, inventory or peak RSS budget".into());
            }
            if resource
                .timeout_seconds
                .is_some_and(|seconds| !(1..=600).contains(&seconds))
            {
                return Err("resource probe timeout must be between 1 and 600 seconds".into());
            }
        }
        if let Some(double) = &self.double_gate {
            if double.schema_version != 1 {
                return Err("double-gate block must be schema 1".into());
            }
            for (path, hash) in [
                (&double.scenes_file, &double.scenes_sha256),
                (&double.manifest, &double.manifest_sha256),
                (&double.gates, &double.gates_sha256),
                (&double.metrics, &double.metrics_sha256),
                (&double.calibration, &double.calibration_sha256),
            ] {
                workspace_path(Path::new("."), path)?;
                if !valid_sha256(hash) {
                    return Err("double-gate evidence hashes must be SHA-256".into());
                }
            }
            if !(0.0..=1.0).contains(&double.semantic.area_ratio_min)
                || !(double.semantic.area_ratio_min..=2.0).contains(&double.semantic.area_ratio_max)
                || !(0.0..=1.0).contains(&double.semantic.mask_mismatch_ratio)
                || !(0.0..=1.0).contains(&double.semantic.color_mismatch_ratio)
                || !(0.0..=1.0).contains(&double.semantic.color_orphan_share)
                || !(0.0..=1.0).contains(&double.semantic.stroke_color_ratio)
            {
                return Err("semantic ratios must stay inside [0,1]".into());
            }
            if double.aa.strong_delta <= 0 {
                return Err("AA strong_delta must be positive".into());
            }
            let mut families = HashSet::new();
            for budget in &double.aa.family_budgets {
                if !families.insert(budget.family.as_str())
                    || !(0.0..=255.0).contains(&budget.alpha_mae)
                    || budget.outside_strong < 0
                    || !(0.0..=1.0).contains(&budget.area_ratio)
                {
                    return Err("invalid or duplicate AA family budget".into());
                }
            }
            let mut cases: HashSet<(&str, &str)> = HashSet::new();
            for negative in &double.negatives {
                let recognized = !negative.applicable
                    || DOUBLE_GATE_IDS.contains(&negative.expected_catch.as_str())
                    || negative.expected_catch == "both";
                if !recognized
                    || !families.contains(&negative.family.as_str())
                    || !cases.insert((negative.scene.as_str(), negative.defect.as_str()))
                {
                    return Err("invalid negative case, family or duplicate scene/defect".into());
                }
            }
            for family in &double.families {
                if !families.contains(family.as_str()) {
                    return Err("double-gate family has no frozen AA budget".into());
                }
                if double
                    .honest_maxima
                    .iter()
                    .filter(|maximum| maximum.family == *family)
                    .count()
                    != 1
                {
                    return Err("each family needs exactly one honest maximum".into());
                }
            }
            if double.scripts.is_empty()
                || double
                    .scripts
                    .iter()
                    .any(|script| script.constants.is_empty())
            {
                return Err("double-gate scripts and their constants must be frozen".into());
            }
            let mut script_paths = HashSet::new();
            for script in &double.scripts {
                workspace_path(Path::new("."), &script.path)?;
                if !script_paths.insert(script.path.as_str()) || !valid_sha256(&script.sha256) {
                    return Err("invalid or duplicate gate-script identity".into());
                }
            }
            let mut constant_names = HashSet::new();
            for script in &double.scripts {
                for (name, _value) in &script.constants {
                    if !constant_names.insert(name.as_str()) {
                        return Err("duplicate frozen constant name".into());
                    }
                }
            }
            // Single-source-of-truth binding: `semantic.*`, `aa.strong_delta`
            // and the per-family budgets are typed views of the same numbers
            // the gate scripts contain. Each typed field must equal the
            // frozen script constant it maps to, so a hand edit of either
            // side is rejected instead of silently forking the truth.
            let constant = |name: &str| -> Result<&serde_json::Value> {
                double
                    .scripts
                    .iter()
                    .find_map(|script| {
                        script
                            .constants
                            .iter()
                            .find(|(key, _)| key == name)
                            .map(|(_, value)| value)
                    })
                    .ok_or_else(|| format!("semantic field {name} has no frozen constant").into())
            };
            let declared_fields = [
                ("BBOX_TOLERANCE", double.semantic.bbox_tolerance as f64),
                ("AREA_RATIO_MIN", double.semantic.area_ratio_min),
                ("AREA_RATIO_MAX", double.semantic.area_ratio_max),
                (
                    "DASH_PHASE_TOLERANCE",
                    double.semantic.dash_phase_tolerance as f64,
                ),
                (
                    "DASH_RUN_COUNT_TOLERANCE",
                    double.semantic.dash_run_count_tolerance as f64,
                ),
                ("CAP_RADIUS_TOLERANCE", double.semantic.cap_radius_tolerance),
                (
                    "SELF_OVERLAP_ALPHA_TOLERANCE",
                    double.semantic.self_overlap_alpha_tolerance as f64,
                ),
                (
                    "CLIP_OUTSIDE_MAX_INK",
                    double.semantic.clip_outside_max_ink as f64,
                ),
                (
                    "INTERIOR_COLOR_TOLERANCE",
                    double.semantic.interior_color_tolerance as f64,
                ),
                ("MASK_MISMATCH_RATIO", double.semantic.mask_mismatch_ratio),
                ("COLOR_MISMATCH_RATIO", double.semantic.color_mismatch_ratio),
                ("COLOR_DELTA", double.semantic.color_delta as f64),
                (
                    "COLOR_ORPHAN_LIMIT",
                    double.semantic.color_orphan_limit as f64,
                ),
                ("COLOR_ORPHAN_SHARE", double.semantic.color_orphan_share),
                ("STROKE_COLOR_MEAN", double.semantic.stroke_color_mean),
                ("STROKE_ALPHA_MEAN", double.semantic.stroke_alpha_mean),
                ("STROKE_COLOR_RATIO", double.semantic.stroke_color_ratio),
                ("STRONG_DELTA", double.aa.strong_delta as f64),
            ];
            for (name, declared) in declared_fields {
                let frozen = constant(name)?;
                if !frozen.as_f64().is_some_and(|frozen| frozen == declared) {
                    return Err(format!(
                        "semantic constant {name} is {declared} but the frozen script says {frozen}"
                    )
                    .into());
                }
            }
            for budget in &double.aa.family_budgets {
                for (field, declared) in [
                    ("alpha_mae", budget.alpha_mae),
                    ("outside_strong", budget.outside_strong as f64),
                    ("area_ratio", budget.area_ratio),
                ] {
                    let name = format!("{}.{}", budget.family, field);
                    let frozen = constant(&name)?;
                    if !frozen.as_f64().is_some_and(|frozen| frozen == declared) {
                        return Err(format!(
                            "family budget {name} is {declared} but the frozen script says {frozen}"
                        )
                        .into());
                    }
                }
            }
        }
        if self.required_gates.contains(&Gate::Image)
            && self.thresholds_calibrated
            && [
                self.image_thresholds.max_rgb_mae,
                self.image_thresholds.max_rgb_rmse,
                self.image_thresholds.max_changed_pixel_fraction,
                self.image_thresholds.max_bbox_edge_difference_px,
                self.image_thresholds.min_ssim,
            ]
            .iter()
            .any(Option::is_none)
        {
            return Err("calibrated image thresholds require MAE, RMSE, changed-pixel fraction, bbox and SSIM limits".into());
        }
        for value in [
            self.image_thresholds.max_rgb_mae,
            self.image_thresholds.max_rgb_rmse,
            self.image_thresholds.max_bbox_edge_difference_px,
            self.performance.min_speedup,
            self.performance.max_small_case_p95_regression_fraction,
        ]
        .into_iter()
        .flatten()
        {
            if !value.is_finite() || value < 0.0 {
                return Err("thresholds must be finite and nonnegative".into());
            }
        }
        for value in [
            self.image_thresholds.max_changed_pixel_fraction,
            self.image_thresholds.min_ssim,
        ]
        .into_iter()
        .flatten()
        {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err("fraction/SSIM threshold outside [0,1]".into());
            }
        }
        if self.performance.min_paired_rounds < 5 {
            return Err("performance acceptance requires at least five paired rounds".into());
        }
        if !matches!(
            self.performance.endpoint.as_str(),
            ENDPOINT_READBACK | ENDPOINT_RENDER_COMPLETION
        ) {
            return Err("unsupported performance endpoint".into());
        }
        if self.id == "gpu-line-v1" && self.performance.endpoint != ENDPOINT_READBACK {
            return Err("gpu-line-v1 requires the CPU-readable-RGBA endpoint".into());
        }
        if matches!(
            self.id.as_str(),
            "gpu-line-v2"
                | "gpu-line-round-v2"
                | "gpu-line-square-v1"
                | "gpu-line-curve-v1"
                | "gpu-line-close-v1"
        ) && self.performance.endpoint != ENDPOINT_RENDER_COMPLETION
        {
            return Err(
                "this GPU line profile requires the render-target completion endpoint".into(),
            );
        }
        if self.id == "gpu-line-round-v1" && self.performance.endpoint != ENDPOINT_READBACK {
            return Err("historical Round v1 requires the readback endpoint".into());
        }
        if self.performance.max_memory_bytes == Some(0)
            || self
                .performance
                .baseline_sha256
                .as_deref()
                .is_some_and(|value| !valid_sha256(value))
        {
            return Err("invalid performance memory budget or baseline SHA-256".into());
        }
        let mut workload_ids = HashSet::new();
        for workload in &self.performance.workloads {
            if let Some(path) = &workload.input_path {
                workspace_path(Path::new("."), path)?;
            }
            if !safe_id(&workload.id)
                || !workload_ids.insert(&workload.id)
                || !valid_sha256(&workload.input_sha256)
                || workload.frames_per_round < 20
            {
                return Err("invalid or duplicate performance workload; at least 20 frames per round required".into());
            }
        }
        if self
            .performance
            .min_speedup
            .is_some_and(|value| value <= 0.0)
        {
            return Err("min_speedup must be strictly positive or null".into());
        }
        if [
            self.image_thresholds.max_rgb_mae,
            self.image_thresholds.max_rgb_rmse,
        ]
        .into_iter()
        .flatten()
        .any(|value| value > 255.0)
        {
            return Err("8-bit RGB thresholds cannot exceed 255".into());
        }
        let mut ids = HashSet::new();
        for case in &self.cases {
            if !safe_id(&case.id)
                || !ids.insert(&case.id)
                || case.width == 0
                || case.height == 0
                || !case.dpi.is_finite()
                || case.dpi <= 0.0
                || case.input_sha256.len() != 64
                || !case
                    .input_sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
            {
                return Err("invalid or duplicate case identity/dimensions/hash".into());
            }
            let mut names = HashSet::new();
            for roi in &case.rois {
                let [left, top, right, bottom] = roi.bounds;
                if !safe_id(&roi.name)
                    || !names.insert(&roi.name)
                    || left >= right
                    || top >= bottom
                    || right > case.width
                    || bottom > case.height
                    || !matches!(roi.invariant.as_str(), "empty" | "compare")
                {
                    return Err("invalid or duplicate ROI".into());
                }
            }
        }
        Ok(())
    }
}
