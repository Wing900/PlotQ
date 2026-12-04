use super::{EXPERIMENT, binary, checked_command, execute, python, read, write};
use crate::evidence::Receipt;
use crate::{Result, Standard, Status, sha256, workspace_path};
use serde_json::{Value, json};
use std::path::Path;

fn specifications(root: &Path, standard: &Standard) -> Result<Value> {
    let fixture = workspace_path(
        root,
        standard
            .fixture_root
            .as_deref()
            .ok_or("fixture root missing")?,
    )?;
    read(&fixture.join("cases.json"))
}

pub(super) fn validate_fixtures(root: &Path, standard: &Standard) -> Result<()> {
    let manifest = specifications(root, standard)?;
    let cases = manifest["cases"]
        .as_array()
        .ok_or("case inventory missing")?;
    let mut ids = std::collections::HashSet::new();
    for case in cases {
        let name = case["id"].as_str().ok_or("case id missing")?;
        if !crate::safe_id(name) {
            return Err("unsafe case id".into());
        }
        for (index, frame) in case["frames"]
            .as_array()
            .ok_or("frames missing")?
            .iter()
            .enumerate()
        {
            let mut expected_frame = frame.clone();
            expected_frame
                .as_object_mut()
                .ok_or("frame must be an object")?
                .entry("rois")
                .or_insert(json!([]));
            let id = format!("{name}-frame-{index}");
            if !ids.insert(id.clone()) {
                return Err("duplicate frozen frame".into());
            }
            let spec = standard
                .cases
                .iter()
                .find(|spec| spec.id == id)
                .ok_or("frame missing from profile")?;
            let path = workspace_path(
                root,
                standard
                    .fixture_root
                    .as_deref()
                    .ok_or("fixture root missing")?,
            )?
            .join(&id)
            .join("input.json");
            if sha256(&path)? != spec.input_sha256
                || read(&path)? != expected_frame
                || frame["width"] != spec.width
                || frame["height"] != spec.height
                || frame["dpi"].as_f64() != Some(spec.dpi)
                || frame.get("rois").cloned().unwrap_or(json!([]))
                    != serde_json::to_value(&spec.rois)?
            {
                return Err(format!("frozen frame/profile mismatch: {id}").into());
            }
        }
    }
    if ids.len() != standard.cases.len() {
        return Err("profile frame inventory mismatch".into());
    }
    Ok(())
}

fn commands(
    root: &Path,
    output: &Path,
    standard: &Standard,
) -> Result<Vec<(String, std::path::PathBuf, Vec<String>)>> {
    let inputs = workspace_path(
        root,
        standard
            .fixture_root
            .as_deref()
            .ok_or("fixture root missing")?,
    )?
    .join("cases.json");
    let images = output.join("images");
    Ok(vec![
        (
            "build-images".into(),
            "cargo".into(),
            [
                "build",
                "--release",
                "--locked",
                "-p",
                "gx-gpu-line",
                "--bin",
                "validation",
            ]
            .map(str::to_string)
            .to_vec(),
        ),
        (
            "generate-images".into(),
            binary(root, "validation"),
            vec![inputs.display().to_string(), images.display().to_string()],
        ),
        (
            "official-baseline".into(),
            python(root),
            vec![
                "-I".into(),
                root.join(format!(
                    "{EXPERIMENT}/validation/official_agg_validation.py"
                ))
                .display()
                .to_string(),
                images.display().to_string(),
            ],
        ),
        (
            "compare-images".into(),
            python(root),
            vec![
                "-I".into(),
                root.join(format!("{EXPERIMENT}/validation/compare_validation.py"))
                    .display()
                    .to_string(),
                images.display().to_string(),
            ],
        ),
    ])
}

pub(super) fn collect(
    root: &Path,
    standard: &Standard,
    output: &Path,
    receipt: &mut Receipt,
) -> Result<bool> {
    for (id, program, args) in commands(root, output, standard)? {
        if !execute(root, output, receipt, &id, &program, args)? {
            return Ok(false);
        }
    }
    let images = output.join("images");
    let mut frames = Vec::new();
    let manifest = specifications(root, standard)?;
    for case in manifest["cases"]
        .as_array()
        .ok_or("case inventory missing")?
    {
        let name = case["id"].as_str().ok_or("case id missing")?;
        for index in 0..case["frames"].as_array().ok_or("frames missing")?.len() {
            let relative = format!("cases/{name}/frame-{index}");
            let mut hashes = serde_json::Map::new();
            for name in [
                "frame.json",
                "candidate.png",
                "reference.png",
                "gx-render.json",
                "baseline-identity.json",
                "metrics.json",
                "diff.png",
            ] {
                hashes.insert(
                    name.into(),
                    json!(sha256(&images.join(&relative).join(name))?),
                );
            }
            frames.push(
                json!({"id":format!("{name}-frame-{index}"), "directory":relative, "files":hashes}),
            );
        }
    }
    write(
        &images.join("gpu-line-evidence.json"),
        &json!({
            "schema_version":1, "source_sha256":receipt.source_sha256,
            "standard_sha256":receipt.standard_sha256, "frames":frames
        }),
    )?;
    Ok(true)
}

pub(crate) fn inspect(root: &Path, images: &Path, standard: &Standard) -> (Status, String) {
    if !images.join("gpu-line-evidence.json").exists() {
        return (
            Status::NotRun,
            "Missing fixed-runner GPU line image evidence".into(),
        );
    }
    match assess(root, images, standard) {
        Ok(()) => {
            if standard.baseline_manifest.is_some() && standard.thresholds_calibrated {
                (
                    Status::Pass,
                    format!(
                        "Recomputed PNG, SSIM, ROI invariants and frozen baseline identity for {} frames; every frame is inside the calibrated thresholds.",
                        standard.cases.len()
                    ),
                )
            } else {
                (
                    Status::ReviewRequired,
                    format!(
                        "Recomputed PNG and ROI invariants for {} frozen frames. Baseline approval, calibrated negative controls, thresholds and SSIM remain pending; no image PASS promotion.",
                        standard.cases.len()
                    ),
                )
            }
        }
        Err(error) => (Status::Fail, error.to_string()),
    }
}

/// Verify the run's official reference images against the frozen baseline set.
///
/// The baseline is produced by the official renderer and pinned by hash. This
/// keeps a candidate run from rewriting its own references: a differing
/// reference is a failure, never a silent refresh.
fn verify_baseline(
    root: &Path,
    images: &Path,
    standard: &Standard,
    records: &[Value],
) -> Result<()> {
    let path = standard
        .baseline_manifest
        .as_deref()
        .ok_or("baseline manifest absent")?;
    let manifest = read(&workspace_path(root, path)?)?;
    if manifest["schema_version"] != 1
        || manifest["profile"].as_str() != Some(standard.id.as_str())
        || manifest["producer"].as_str().is_none_or(str::is_empty)
    {
        return Err("baseline manifest identity mismatch".into());
    }
    let frames = manifest["frames"]
        .as_array()
        .ok_or("baseline frame inventory missing")?;
    if frames.len() != standard.cases.len() || records.len() != frames.len() {
        return Err("baseline frame inventory mismatch".into());
    }
    for record in records {
        let id = record
            .get("id")
            .and_then(Value::as_str)
            .ok_or("frame id missing")?;
        let frozen: Vec<_> = frames
            .iter()
            .filter(|frame| frame["id"].as_str() == Some(id))
            .collect();
        if frozen.len() != 1 {
            return Err(format!("baseline frame missing or duplicated: {id}").into());
        }
        let directory = record
            .get("directory")
            .and_then(Value::as_str)
            .ok_or("frame directory missing")?;
        let reference = workspace_path(images, directory)?.join("reference.png");
        if frozen[0]["reference_sha256"].as_str() != Some(sha256(&reference)?.as_str()) {
            return Err(format!("reference image differs from the frozen baseline: {id}").into());
        }
    }
    Ok(())
}

fn assess(root: &Path, images: &Path, standard: &Standard) -> Result<()> {
    validate_fixtures(root, standard)?;
    let output = images.parent().ok_or("image evidence parent missing")?;
    let receipt = super::receipt(root, output, standard)?;
    if !receipt.execute_images || receipt.image_directory.as_deref() != Some("images") {
        return Err("image execution receipt absent".into());
    }
    for (id, program, args) in commands(root, output, standard)? {
        let matches: Vec<_> = receipt.commands.iter().filter(|c| c.id == id).collect();
        if matches.len() != 1 {
            return Err("missing or duplicate image command".into());
        }
        checked_command(matches[0], &program, &args, output)?;
    }
    let record = read(&images.join("gpu-line-evidence.json"))?;
    if record["schema_version"] != 1
        || record["source_sha256"] != receipt.source_sha256
        || record["standard_sha256"] != receipt.standard_sha256
    {
        return Err("image source/profile identity mismatch".into());
    }
    let frames = record["frames"]
        .as_array()
        .ok_or("missing frame inventory")?;
    if frames.len() != standard.cases.len() {
        return Err("image frame inventory mismatch".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut hardware = None;
    for frame in frames {
        let id = frame["id"].as_str().ok_or("frame id missing")?;
        if !seen.insert(id) {
            return Err("duplicate frame evidence".into());
        }
        let case = standard
            .cases
            .iter()
            .find(|c| c.id == id)
            .ok_or("unexpected frame")?;
        let relative = frame["directory"]
            .as_str()
            .ok_or("frame directory missing")?;
        let (name, index) = id.rsplit_once("-frame-").ok_or("invalid frame id")?;
        if relative != format!("cases/{name}/frame-{index}") {
            return Err("frame path mismatch".into());
        }
        let dir = workspace_path(images, relative)?;
        for file in [
            "frame.json",
            "candidate.png",
            "reference.png",
            "gx-render.json",
            "baseline-identity.json",
            "metrics.json",
            "diff.png",
        ] {
            if frame["files"][file].as_str() != Some(sha256(&dir.join(file))?.as_str()) {
                return Err(format!("image evidence hash mismatch: {id}/{file}").into());
            }
        }
        let hash = sha256(&dir.join("frame.json"))?;
        if hash != case.input_sha256 {
            return Err("rendered input differs from frozen fixture".into());
        }
        let official = read(&dir.join("baseline-identity.json"))?;
        let gpu = read(&dir.join("gx-render.json"))?;
        if official["matplotlib_version"] != "3.11.2"
            || official["backend"] != "Agg"
            || official["input_sha256"] != hash
            || official["reference_sha256"] != sha256(&dir.join("reference.png"))?
            || gpu["candidate_sha256"] != sha256(&dir.join("candidate.png"))?
            || gpu["case"] != name
            || gpu["frame"].as_u64() != Some(index.parse()?)
            || gpu["width"] != case.width
            || gpu["height"] != case.height
            || gpu["dpi"].as_f64() != Some(case.dpi)
        {
            return Err("official/GPU identity mismatch".into());
        }
        if official["executable"].as_str().is_none_or(str::is_empty)
            || official["matplotlib_file"]
                .as_str()
                .is_none_or(str::is_empty)
            || official["width"] != case.width
            || official["height"] != case.height
            || official["dpi"].as_f64() != Some(case.dpi)
        {
            return Err("official runtime/size identity missing".into());
        }
        let renderer = &gpu["renderer"];
        if !matches!(
            renderer["device_type"].as_str(),
            Some("IntegratedGpu" | "DiscreteGpu")
        ) || renderer["sample_count"] != 4
            || renderer["format"] != "Rgba8UnormSrgb"
            || renderer["adapter"].as_str().is_none_or(str::is_empty)
            || renderer["backend"].as_str().is_none_or(str::is_empty)
        {
            return Err("hardware GPU/MSAA/sRGB identity missing".into());
        }
        if hardware
            .as_ref()
            .is_some_and(|previous| previous != renderer)
        {
            return Err("GPU changed during image execution".into());
        }
        hardware = Some(renderer.clone());
        // Empty/single are explicit frozen empty-image fixtures, never accepted for arbitrary scenes.
        // A closed subpath with fewer than three generated points draws nothing, so its
        // single-point and all-duplicate-vertex fixtures are empty by contract.
        let expect_empty = matches!(name, "empty" | "single" | "zero-on")
            || name.starts_with("close-degenerate-single")
            || name.starts_with("close-degenerate-all-duplicate");
        crate::evidence::inspect_line_pixels(&dir, standard, case, expect_empty)?;
    }
    if standard.baseline_manifest.is_some() {
        verify_baseline(root, images, standard, frames)?;
    }
    // Metrics files are evidence artifacts; producer-reported scores are never used for gate decisions.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_frames_match_profile_and_reject_tampered_identity() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .ok_or("workspace root unavailable")?;
        let mut standard = Standard::load(&root.join("acceptance/standards/gpu-line-v1.json"))?;
        assert_eq!(standard.cases.len(), 23);
        validate_fixtures(root, &standard)?;
        let v2 = Standard::load(&root.join("acceptance/standards/gpu-line-v2.json"))?;
        validate_fixtures(root, &v2)?;
        standard.cases[0].input_sha256 = "0".repeat(64);
        assert!(validate_fixtures(root, &standard).is_err());
        Ok(())
    }
}
