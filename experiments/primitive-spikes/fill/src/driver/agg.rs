//! Agg reference: the official Matplotlib Agg backend, run through Python.
//!
//! The reference is produced by `experiments/primitive-spikes/fill/agg_reference.py`,
//! which draws the same scene with `matplotlib.path.Path` +
//! `matplotlib.patches.PathPatch` on an `Agg` canvas at the same pixel size and
//! writes a straight RGBA8 raw file plus a small JSON description.
//!
//! The spike never re-implements Agg. It shells out to the installed Matplotlib
//! and reads the raw bytes, so the comparison is against the official
//! rasteriser rather than a second guess at its rules.

use std::path::{Path, PathBuf};
use std::process::Command;

/// One patch of an ordered Agg reference: its closed rings and its colour.
pub type AggPatch = (Vec<Vec<[f64; 2]>>, [u8; 4]);

/// One Agg reference image.
#[derive(Debug, Clone, PartialEq)]
pub struct AggReference {
    /// Straight RGBA8 pixels, row 0 at the top.
    pub rgba: Vec<u8>,
    /// Image width.
    pub width: u32,
    /// Image height.
    pub height: u32,
    /// Python and Matplotlib versions the reference came from.
    pub versions: String,
}

/// Render one polygon scene with Agg.
///
/// `points` are data-space ring points, `view` maps them to display pixels, and
/// `colour` is straight sRGB8. The script receives the already-mapped display
/// points so both renderers share one coordinate mapping.
///
/// # Errors
///
/// The returned message names the failing step: script path, process exit or
/// missing output file.
pub fn render_polygon(
    script: &Path,
    work_dir: &Path,
    name: &str,
    display_points: &[[f64; 2]],
    colour: [u8; 4],
    width: u32,
    height: u32,
) -> Result<AggReference, String> {
    render_rings(
        script,
        work_dir,
        name,
        &[display_points.to_vec()],
        colour,
        width,
        height,
    )
}

/// Render several closed rings as one Agg path.
///
/// A band is one ring per run, so the reference draws them as a single patch.
/// Each ring is closed here, which is what Agg's `CLOSEPOLY` code expects.
///
/// # Errors
///
/// The returned message names the failing step: script path, process exit or
/// missing output file.
pub fn render_rings(
    script: &Path,
    work_dir: &Path,
    name: &str,
    rings: &[Vec<[f64; 2]>],
    colour: [u8; 4],
    width: u32,
    height: u32,
) -> Result<AggReference, String> {
    let input = work_dir.join(format!("{name}-agg-input.json"));
    let output = work_dir.join(format!("{name}-agg.rgba"));
    let mut json = String::from("{\"rings\":[");
    for (ring_index, ring) in rings.iter().enumerate() {
        if ring_index > 0 {
            json.push(',');
        }
        json.push('[');
        for (index, point) in ring.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&format!("[{},{}]", point[0], point[1]));
        }
        json.push(']');
    }
    json.push_str(&format!(
        "],\"colour\":[{},{},{},{}],\"width\":{width},\"height\":{height}}}",
        colour[0], colour[1], colour[2], colour[3]
    ));
    std::fs::write(&input, json).map_err(|error| format!("write input: {error}"))?;
    let status = Command::new("python")
        .arg(script)
        .arg(&input)
        .arg(&output)
        .status()
        .map_err(|error| format!("spawn python: {error}"))?;
    if !status.success() {
        return Err(format!("agg script exited with {status}"));
    }
    let rgba = std::fs::read(&output).map_err(|error| format!("read output: {error}"))?;
    let versions = Command::new("python")
        .arg("-c")
        .arg("import sys, matplotlib; print(sys.version.split()[0], matplotlib.__version__)")
        .output()
        .map_err(|error| format!("python version probe: {error}"))?;
    Ok(AggReference {
        rgba,
        width,
        height,
        versions: String::from_utf8_lossy(&versions.stdout).trim().to_string(),
    })
}

/// Render several patches in painter order, each with its own colour.
///
/// The ordered-alpha scene needs this: two translucent patches that overlap
/// must be drawn as two patches in one order, which is exactly what Agg does
/// and what the candidate's per-artist draws do. Drawing them as one multi-ring
/// path would let Agg's non-zero fill rule merge them, which is a different
/// picture.
///
/// `patches` is a list of `(rings, colour)` in painter order.
///
/// # Errors
///
/// The returned message names the failing step: input write, process exit or
/// missing output file.
pub fn render_ordered_rings(
    script: &Path,
    work_dir: &Path,
    name: &str,
    patches: &[AggPatch],
    width: u32,
    height: u32,
) -> Result<AggReference, String> {
    let input = work_dir.join(format!("{name}-agg-input.json"));
    let output = work_dir.join(format!("{name}-agg.rgba"));
    let mut json = String::from("{\"patches\":[");
    for (patch_index, (rings, colour)) in patches.iter().enumerate() {
        if patch_index > 0 {
            json.push(',');
        }
        json.push_str("{\"rings\":[");
        for (ring_index, ring) in rings.iter().enumerate() {
            if ring_index > 0 {
                json.push(',');
            }
            json.push('[');
            for (index, point) in ring.iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json.push_str(&format!("[{},{}]", point[0], point[1]));
            }
            json.push(']');
        }
        json.push_str(&format!(
            "],\"colour\":[{},{},{},{}]}}",
            colour[0], colour[1], colour[2], colour[3]
        ));
    }
    json.push_str(&format!("],\"width\":{width},\"height\":{height}}}"));
    std::fs::write(&input, json).map_err(|error| format!("write input: {error}"))?;
    let status = Command::new("python")
        .arg(script)
        .arg(&input)
        .arg(&output)
        .status()
        .map_err(|error| format!("spawn python: {error}"))?;
    if !status.success() {
        return Err(format!("agg script exited with {status}"));
    }
    let rgba = std::fs::read(&output).map_err(|error| format!("read output: {error}"))?;
    let versions = Command::new("python")
        .arg("-c")
        .arg("import sys, matplotlib; print(sys.version.split()[0], matplotlib.__version__)")
        .output()
        .map_err(|error| format!("python version probe: {error}"))?;
    Ok(AggReference {
        rgba,
        width,
        height,
        versions: String::from_utf8_lossy(&versions.stdout).trim().to_string(),
    })
}

/// Path of the Agg script relative to the experiment crate.
pub fn default_script(manifest_dir: &Path) -> PathBuf {
    manifest_dir.join("agg_reference.py")
}

/// Time Agg's `draw()` over several frames on one canvas.
///
/// Figure construction, path building and interpreter start stay outside the
/// measurement, so the returned durations are comparable to a steady-state GPU
/// frame. `rings` are display-space rings, `frames` the sample count and
/// `warmup` the discarded frames.
///
/// # Errors
///
/// The returned message names the failing step: input write, process exit,
/// missing output or unparseable timing JSON.
#[allow(clippy::too_many_arguments)]
pub fn time_draw(
    script: &Path,
    work_dir: &Path,
    name: &str,
    rings: &[Vec<[f64; 2]>],
    colour: [u8; 4],
    width: u32,
    height: u32,
    frames: usize,
    warmup: usize,
) -> Result<Vec<u64>, String> {
    let input = work_dir.join(format!("{name}-agg-timing.json"));
    let mut json = String::from("{\"rings\":[");
    for (ring_index, ring) in rings.iter().enumerate() {
        if ring_index > 0 {
            json.push(',');
        }
        json.push('[');
        for (index, point) in ring.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&format!("[{},{}]", point[0], point[1]));
        }
        json.push(']');
    }
    json.push_str(&format!(
        "],\"colour\":[{},{},{},{}],\"width\":{width},\"height\":{height},\"frames\":{frames},\"warmup\":{warmup}}}",
        colour[0], colour[1], colour[2], colour[3]
    ));
    std::fs::write(&input, json).map_err(|error| format!("write input: {error}"))?;
    let output = Command::new("python")
        .arg(script)
        .arg(&input)
        .arg("--timing")
        .output()
        .map_err(|error| format!("spawn python: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "agg timing exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with('{'))
        .ok_or_else(|| format!("no timing JSON in output: {text}"))?;
    let parsed: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("parse timing: {error}"))?;
    let samples = parsed
        .get("draw_ns")
        .and_then(|value| value.as_array())
        .ok_or_else(|| "timing JSON has no draw_ns array".to_string())?;
    samples
        .iter()
        .map(|value| {
            value
                .as_u64()
                .ok_or_else(|| "draw_ns entry is not an integer".to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::default_script;
    use std::path::Path;

    #[test]
    fn script_path_is_inside_the_crate() {
        let path = default_script(Path::new("/crate"));
        assert!(path.ends_with("agg_reference.py"));
    }
}
