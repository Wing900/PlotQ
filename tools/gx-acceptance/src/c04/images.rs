//! Independently recomputed image metrics plus the existing C04 negative controls.
use super::profile::{ImageLimits, Profile};
use crate::{Result, Status, sha256, workspace_path};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use tiny_skia::Pixmap;

pub(super) fn inspect(
    root: &Path,
    evidence: &Path,
    profile: &Profile,
) -> Result<(Status, Vec<String>)> {
    let approved: Option<BTreeMap<String, String>> = if let Some(f) = &profile.baseline_manifest {
        Some(serde_json::from_slice(&fs::read(workspace_path(
            root, &f.path,
        )?)?)?)
    } else {
        None
    };
    let mut metrics = Vec::new();
    let mut expected = 0;
    for suite in &profile.image_suites {
        let dir = evidence.join(&suite.id);
        let comparison: Value = serde_json::from_slice(&fs::read(dir.join("comparison.json"))?)?;
        if comparison["scenes_sha256"] != suite.input.sha256
            || comparison["candidate_source_identity"]["verified"] != "unchanged"
            || comparison["hard_failures"]
                .as_array()
                .is_none_or(|v| !v.is_empty())
        {
            return Err("C04 image input, identity or hard invariant failed".into());
        }
        let frames = comparison["frames"]
            .as_array()
            .ok_or("C04 image frames missing")?;
        let input: Value =
            serde_json::from_slice(&fs::read(workspace_path(root, &suite.input.path)?)?)?;
        let frames = super::image_inventory::validate(&input, frames, suite.frames)?;
        expected += suite.frames;
        for frame in frames {
            if !["PASS", "REVIEW_REQUIRED"].contains(&frame["status"].as_str().unwrap_or("")) {
                return Err("C04 frame failed or missing".into());
            }
            let relative = frame["path"].as_str().ok_or("missing frame path")?;
            let r = workspace_path(&dir.join("reference"), &format!("{relative}/reference.png"))?;
            let c = workspace_path(&dir.join("candidate"), &format!("{relative}/candidate.png"))?;
            let reference = Pixmap::decode_png(&fs::read(&r)?)?;
            let candidate = Pixmap::decode_png(&fs::read(&c)?)?;
            let metric = crate::evidence::c04_pixels(&reference, &candidate)?;
            let key = format!("{}/{relative}", suite.id);
            if let Some(baseline) = &approved
                && baseline.get(&key) != Some(&sha256(&r)?)
            {
                return Err(format!("C04 reference differs from approved baseline: {key}").into());
            }
            if let Some(limits) = &profile.image_limits {
                check_limits(&metric, limits)?;
            }
            metrics.push(json!({"frame":key,"metrics":metric}));
        }
    }
    if approved.as_ref().is_some_and(|b| b.len() != expected) {
        return Err("C04 approved baseline inventory differs".into());
    }
    // Recomputed numbers are returned in the report; evaluate does not mutate evidence.
    let mut details = vec![
        format!(
            "{} frames; independent Rust PNG metrics; reference/candidate and negative-control invariants verified",
            metrics.len()
        ),
        serde_json::to_string(&metrics)?,
    ];
    let status = if approved.is_some() {
        Status::Pass
    } else {
        details.push("C04 baseline and image limits are not approved".into());
        Status::ReviewRequired
    };
    Ok((status, details))
}
pub(super) fn check_limits(metric: &Value, limits: &ImageLimits) -> Result<()> {
    for (key, max) in [
        ("rgb_mae", limits.max_mae),
        ("rgb_rmse", limits.max_rmse),
        ("changed_pixel_fraction", limits.max_changed_fraction),
        ("bbox_px", limits.max_bbox_px),
    ] {
        let value = metric[key]
            .as_f64()
            .ok_or("missing/invalid C04 pixel metric")?;
        if !value.is_finite() || value > max {
            return Err(format!("C04 image metric {key} exceeds approved limit").into());
        }
    }
    if metric["ssim"]
        .as_f64()
        .is_none_or(|v| !v.is_finite() || v < limits.min_ssim)
    {
        return Err("C04 SSIM below approved limit".into());
    }
    if metric["alpha_equal"] != true {
        return Err("C04 alpha differs".into());
    }
    Ok(())
}
