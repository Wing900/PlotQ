//! Frozen C04 input inventory and pending/approved budgets.
use crate::{Result, sha256, workspace_path};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Fixture {
    pub path: String,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImageSuite {
    pub id: String,
    pub input: Fixture,
    pub frames: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImageLimits {
    pub max_mae: f64,
    pub max_rmse: f64,
    pub max_changed_fraction: f64,
    pub max_bbox_px: f64,
    pub min_ssim: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PerformanceLimits {
    pub min_speedup: f64,
    pub max_p95_ratio: f64,
    pub max_rss_bytes: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    pub schema_version: u32,
    pub id: String,
    pub scope: String,
    pub image_suites: Vec<ImageSuite>,
    pub timing_inputs: Vec<Fixture>,
    pub resources_standard: Fixture,
    pub min_paired_rounds: usize,
    pub baseline_manifest: Option<Fixture>,
    pub image_limits: Option<ImageLimits>,
    pub baseline_sha256: Option<String>,
    pub performance_limits: Option<PerformanceLimits>,
}
impl Profile {
    pub fn load(root: &Path, path: &Path) -> Result<Self> {
        let p: Self = serde_json::from_slice(&fs::read(path)?)?;
        p.validate(root)?;
        Ok(p)
    }
    pub fn validate(&self, root: &Path) -> Result<()> {
        if self.schema_version != 1
            || self.id != "c04-frame-v1"
            || self.scope.trim().is_empty()
            || self.min_paired_rounds < 5
            || self.min_paired_rounds > 20
            || self.image_suites.len() != 2
            || self.timing_inputs.len() != 2
        {
            return Err("invalid C04 profile scope/inventory".into());
        }
        for (suite, id) in self.image_suites.iter().zip(["order", "composite"]) {
            if suite.id != id || suite.frames == 0 {
                return Err("invalid C04 image suite".into());
            }
            verify(root, &suite.input)?;
        }
        for input in &self.timing_inputs {
            verify(root, input)?;
        }
        verify(root, &self.resources_standard)?;
        if let Some(b) = &self.baseline_manifest {
            verify(root, b)?;
        }
        if self.baseline_manifest.is_some() != self.image_limits.is_some() {
            return Err("C04 image baseline and limits must be approved together".into());
        }
        if let Some(l) = &self.image_limits
            && (![
                l.max_mae,
                l.max_rmse,
                l.max_changed_fraction,
                l.max_bbox_px,
                l.min_ssim,
            ]
            .iter()
            .all(|v| v.is_finite())
                || !(0.0..=255.0).contains(&l.max_mae)
                || !(0.0..=255.0).contains(&l.max_rmse)
                || !(0.0..=1.0).contains(&l.max_changed_fraction)
                || l.max_bbox_px < 0.0
                || !(-1.0..=1.0).contains(&l.min_ssim))
        {
            return Err("invalid C04 image limits".into());
        }
        if self.baseline_sha256.is_some() != self.performance_limits.is_some() {
            return Err("C04 timing baseline identity and limits must be approved together".into());
        }
        if let Some(l) = &self.performance_limits {
            if !l.min_speedup.is_finite()
                || !l.max_p95_ratio.is_finite()
                || l.min_speedup <= 0.0
                || l.max_p95_ratio <= 0.0
                || l.max_rss_bytes == 0
            {
                return Err("invalid C04 performance limits".into());
            }
            if self
                .baseline_sha256
                .as_ref()
                .is_none_or(|h| h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err("invalid approved timing baseline hash".into());
            }
        }
        Ok(())
    }
}
fn verify(root: &Path, f: &Fixture) -> Result<()> {
    if f.sha256.len() != 64 || sha256(&workspace_path(root, &f.path)?)? != f.sha256 {
        return Err(format!("C04 frozen input differs: {}", f.path).into());
    }
    Ok(())
}
