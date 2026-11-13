use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

use crate::resources::{FrozenProbe, ResourceBudget};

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
