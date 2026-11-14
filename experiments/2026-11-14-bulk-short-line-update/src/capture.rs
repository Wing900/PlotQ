//! Image capture and determinism evidence, outside the timing loop.
//!
//! Three labels are captured per arm:
//!
//! - `state-a`  the base state;
//! - `state-b`  the alternate state;
//! - `state-a2` the base state again, with `state-b` rendered in between.
//!
//! `state-a` and `state-a2` must be byte-identical, which proves the frame is
//! a function of its input. Comparing `state-a` across arms is how a control
//! and a candidate are checked for agreement: the merged point upload and the
//! legacy write skip change uploads, never geometry, so the pixels must match.

use std::fs;
use std::path::Path;

use matplotlib_gx_core::render::{OffscreenRenderer, RenderImage};

use crate::png;
use crate::sha256::sha256_hex;
use crate::workload::Scene;

/// The three labels captured per arm, in capture order.
pub const STATE_LABELS: [(&str, bool); 3] =
    [("state-a", false), ("state-b", true), ("state-a2", false)];

/// One captured image.
pub struct StateImage {
    pub label: &'static str,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub sha256: String,
}

impl StateImage {
    fn from_render(label: &'static str, image: RenderImage) -> Self {
        let sha256 = sha256_hex(&image.rgba);
        Self {
            label,
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            sha256,
        }
    }
}

/// Whether `state-a` and `state-a2` agree byte for byte.
pub fn base_state_is_deterministic(images: &[StateImage]) -> Option<bool> {
    let a = images.iter().find(|image| image.label == "state-a")?;
    let a2 = images.iter().find(|image| image.label == "state-a2")?;
    Some(a.sha256 == a2.sha256)
}

/// Render the three states on an already warmed renderer.
///
/// The caller supplies a renderer that has drawn at least one frame, so the
/// capture path never measures resource creation.
pub fn capture_states(
    scene: &Scene,
    renderer: &mut OffscreenRenderer,
    mut commit: impl FnMut(&mut OffscreenRenderer, bool) -> Result<(), String>,
) -> Result<Vec<StateImage>, String> {
    let mut images = Vec::with_capacity(STATE_LABELS.len());
    for (label, alternate) in STATE_LABELS {
        commit(renderer, alternate)?;
        let image = renderer
            .readback_depth()
            .map_err(|error| format!("capture {label} readback: {error:?}"))?;
        images.push(StateImage::from_render(label, image));
    }
    let _ = scene;
    Ok(images)
}

/// Write one image as both `.rgba` and `.png`.
pub fn write_image(dir: &Path, stem: &str, image: &StateImage) -> Result<(), String> {
    let rgba_path = dir.join(format!("{stem}.rgba"));
    fs::write(&rgba_path, &image.rgba)
        .map_err(|error| format!("write {:?}: {error}", rgba_path))?;
    let png_path = dir.join(format!("{stem}.png"));
    png::write_png(&png_path, image.width, image.height, &image.rgba)
        .map_err(|error| format!("write {:?}: {error}", png_path))?;
    Ok(())
}
