//! Agg reference: the official Matplotlib Agg backend, run through Python.
//!
//! The reference is produced by `experiments/primitive-spikes/marker/agg_reference.py`,
//! which draws the same scene with a `PathCollection` of one `MarkerStyle` path
//! on an `Agg` canvas at the same pixel size and DPI, and writes a straight
//! RGBA8 raw file.
//!
//! The spike never re-implements Agg. It shells out to the installed Matplotlib
//! and reads the raw bytes, so the comparison is against the official
//! rasteriser rather than a second guess at its rules.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The interpreter that renders the reference.
///
/// The reference must come from the pinned Matplotlib, so the spike prefers the
/// repository's `.venv-baseline` interpreter and falls back to `python` only
/// when that file is missing. `GX_AGG_PYTHON` overrides both.
pub fn reference_python() -> String {
    if let Ok(explicit) = std::env::var("GX_AGG_PYTHON") {
        return explicit;
    }
    let baseline = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map(|root| {
            root.join(".venv-baseline")
                .join("Scripts")
                .join("python.exe")
        });
    match baseline {
        Some(path) if path.is_file() => path.display().to_string(),
        _ => "python".into(),
    }
}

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

/// One marker the Agg script draws.
#[derive(Debug, Clone, PartialEq)]
pub struct AggMarker {
    /// Matplotlib marker code: `o`, `s` or `^`.
    pub code: &'static str,
    /// Display-pixel offsets, bottom-left origin.
    pub offsets: Vec<[f64; 2]>,
    /// Per-point size in points squared.
    pub sizes: Vec<f64>,
    /// Face colour as straight sRGB8, or `None` for no fill.
    pub face: Option<[u8; 4]>,
    /// Edge colour as straight sRGB8, or `None` for no stroke.
    pub edge: Option<[u8; 4]>,
    /// Stroke width in points.
    pub linewidth: f64,
    /// Per-point face colours as straight sRGB8, empty for the uniform `face`.
    ///
    /// A Collection carries one colour per marker, so a scene whose markers
    /// differ is drawn as one PathCollection with a per-point colour array
    /// rather than as several layers.
    pub colors: Option<Vec<[u8; 4]>>,
}

/// Render one marker scene with Agg.
///
/// # Errors
///
/// The returned message names the failing step: script path, process exit or
/// missing output file.
pub fn render_markers(
    script: &Path,
    work_dir: &Path,
    name: &str,
    marker: &AggMarker,
    dpi: f64,
    width: u32,
    height: u32,
) -> Result<AggReference, String> {
    let input = work_dir.join(format!("{name}-agg-input.json"));
    let output = work_dir.join(format!("{name}-agg.rgba"));
    let mut json = String::from("{\"offsets\":[");
    for (index, offset) in marker.offsets.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&format!("[{},{}]", offset[0], offset[1]));
    }
    json.push_str("],\"sizes\":[");
    for (index, size) in marker.sizes.iter().enumerate() {
        if index > 0 {
            json.push(',');
        }
        json.push_str(&format!("{size}"));
    }
    json.push_str(&format!(
        "],\"marker\":\"{}\",\"linewidth\":{},\"dpi\":{dpi},\"width\":{width},\"height\":{height}",
        marker.code, marker.linewidth
    ));
    match marker.face {
        Some([r, g, b, a]) => json.push_str(&format!(",\"face\":[{r},{g},{b},{a}]")),
        None => json.push_str(",\"face\":null"),
    }
    match marker.edge {
        Some([r, g, b, a]) => json.push_str(&format!(",\"edge\":[{r},{g},{b},{a}]")),
        None => json.push_str(",\"edge\":null"),
    }
    if let Some(colors) = &marker.colors {
        json.push_str(",\"colors\":[");
        for (index, [r, g, b, a]) in colors.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&format!("[{r},{g},{b},{a}]"));
        }
        json.push(']');
    }
    json.push('}');
    std::fs::write(&input, json).map_err(|error| format!("write input: {error}"))?;
    let status = Command::new(reference_python())
        .arg(script)
        .arg(&input)
        .arg(&output)
        .status()
        .map_err(|error| format!("spawn python: {error}"))?;
    if !status.success() {
        return Err(format!("agg script exited with {status}"));
    }
    let rgba = std::fs::read(&output).map_err(|error| format!("read output: {error}"))?;
    let versions = Command::new(reference_python())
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

/// Render several marker layers with Agg, in order, so a scene with per-artist
/// colours gets the same painter order the candidate uses.
///
/// # Errors
///
/// The returned message names the failing step: script path, process exit or
/// missing output file.
pub fn render_layers(
    script: &Path,
    work_dir: &Path,
    name: &str,
    markers: &[AggMarker],
    dpi: f64,
    width: u32,
    height: u32,
) -> Result<AggReference, String> {
    let input = work_dir.join(format!("{name}-agg-input.json"));
    let output = work_dir.join(format!("{name}-agg.rgba"));
    let mut json = String::from("{\"layers\":[");
    for (layer_index, marker) in markers.iter().enumerate() {
        if layer_index > 0 {
            json.push(',');
        }
        json.push_str("{\"offsets\":[");
        for (index, offset) in marker.offsets.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&format!("[{},{}]", offset[0], offset[1]));
        }
        json.push_str("],\"sizes\":[");
        for (index, size) in marker.sizes.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push_str(&format!("{size}"));
        }
        json.push_str(&format!(
            "],\"marker\":\"{}\",\"linewidth\":{}",
            marker.code, marker.linewidth
        ));
        match marker.face {
            Some([r, g, b, a]) => json.push_str(&format!(",\"face\":[{r},{g},{b},{a}]")),
            None => json.push_str(",\"face\":null"),
        }
        match marker.edge {
            Some([r, g, b, a]) => json.push_str(&format!(",\"edge\":[{r},{g},{b},{a}]")),
            None => json.push_str(",\"edge\":null"),
        }
        if let Some(colors) = &marker.colors {
            json.push_str(",\"colors\":[");
            for (index, [r, g, b, a]) in colors.iter().enumerate() {
                if index > 0 {
                    json.push(',');
                }
                json.push_str(&format!("[{r},{g},{b},{a}]"));
            }
            json.push(']');
        }
        json.push('}');
    }
    json.push_str(&format!(
        "],\"dpi\":{dpi},\"width\":{width},\"height\":{height}}}"
    ));
    std::fs::write(&input, json).map_err(|error| format!("write input: {error}"))?;
    let status = Command::new(reference_python())
        .arg(script)
        .arg(&input)
        .arg(&output)
        .status()
        .map_err(|error| format!("spawn python: {error}"))?;
    if !status.success() {
        return Err(format!("agg script exited with {status}"));
    }
    let rgba = std::fs::read(&output).map_err(|error| format!("read output: {error}"))?;
    let versions = Command::new(reference_python())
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
