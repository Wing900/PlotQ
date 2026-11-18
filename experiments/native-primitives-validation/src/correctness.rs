//! Correctness mode: render every scene through the product, write the PNGs,
//! the scene JSON and the per-frame product counters.
//!
//! Readback, PNG encoding and file I/O stay outside every measured endpoint.

use std::path::Path;

use matplotlib_gx_core::render::SceneReport;

use crate::gx;
use crate::json::Value;
use crate::lock::GpuLock;
use crate::png;
use crate::scenes::{Scene, correctness_scenes};
use crate::{HEIGHT, WIDTH};

/// Result of one rendered correctness scene.
pub struct Rendered {
    /// Scene name.
    pub name: String,
    /// Straight RGBA8 bytes, row 0 = top.
    pub rgba: Vec<u8>,
    /// Product counters for the frame.
    pub report: SceneReport,
}

/// Render one scene once and read it back.
///
/// # Errors
///
/// A message naming the failing stage.
pub fn render_scene(
    renderer: &mut matplotlib_gx_core::render::OffscreenRenderer,
    scene: &Scene,
) -> Result<Rendered, String> {
    let built = gx::build(scene).map_err(|error| format!("build {}: {error}", scene.name))?;
    let report = renderer
        .draw_scene_depth(gx::frame(&built, &built.order))
        .map_err(|error| format!("draw {}: {error}", scene.name))?;
    renderer
        .wait_for_last_draw(std::time::Duration::from_secs(60))
        .map_err(|error| format!("wait {}: {error}", scene.name))?;
    let image = renderer
        .readback_depth_straight()
        .map_err(|error| format!("readback {}: {error}", scene.name))?;
    Ok(Rendered {
        name: scene.name.clone(),
        rgba: image.rgba,
        report,
    })
}

/// Write one scene's `input.json`, `gx.png` and `gx-report.json`.
///
/// # Errors
///
/// A message when a file cannot be written.
pub fn write_scene(dir: &Path, scene: &Scene, rendered: &Rendered) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("input.json"),
        scene.to_value().to_json_pretty(),
    )
    .map_err(|e| e.to_string())?;
    let png = png::encode_png(&rendered.rgba, WIDTH, HEIGHT)?;
    std::fs::write(dir.join("gx.png"), png).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("gx.rgba"), &rendered.rgba).map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("gx-report.json"),
        report_value(&rendered.report).to_json_pretty(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Product counters of one frame as JSON.
pub fn report_value(report: &SceneReport) -> Value {
    let mut value = Value::object([
        ("color_passes", report.depth.color_passes.into()),
        ("resolves", report.depth.resolves.into()),
        ("submits", report.depth.submits.into()),
        ("line_draws", report.depth.line_draws.into()),
        ("curve_draws", report.depth.curve_draws.into()),
        ("dash_draws", report.depth.dash_draws.into()),
        ("planned_draws", report.depth.planned_draws.into()),
        ("depth_upload_bytes", report.depth.upload_bytes.into()),
        ("target_bytes", report.depth.target_bytes.into()),
        ("prepare_ns", (report.cpu.prepare.as_nanos() as u64).into()),
        ("encode_ns", (report.cpu.encode.as_nanos() as u64).into()),
        ("submit_ns", (report.cpu.submit.as_nanos() as u64).into()),
    ]);
    value.set(
        "marker",
        Value::object([
            ("collections", report.marker.collections.into()),
            ("markers", report.marker.markers.into()),
            ("points_scanned", report.marker.points_scanned.into()),
            ("point_bytes", report.marker.point_bytes.into()),
            ("descriptor_bytes", report.marker.descriptor_bytes.into()),
            ("uniform_bytes", report.marker.uniform_bytes.into()),
            ("buffer_creations", report.marker.buffer_creations.into()),
            ("bind_group_creations", report.marker.bind_group_creations.into()),
            ("draws", report.marker.draws.into()),
            ("layout_rebuilds", report.marker.layout_rebuilds.into()),
        ]),
    );
    value.set(
        "fill",
        Value::object([
            ("fills", report.fill.fills.into()),
            ("geometry_bytes", report.fill.geometry_bytes.into()),
            ("parameter_bytes", report.fill.parameter_bytes.into()),
            ("upload_spans", report.fill.upload_spans.into()),
            ("buffer_creations", report.fill.buffer_creations.into()),
            ("bind_group_creations", report.fill.bind_group_creations.into()),
            ("draws", report.fill.draws.into()),
        ]),
    );
    value.set(
        "image",
        Value::object([
            ("images", report.image.images.into()),
            ("matrix_bytes", report.image.matrix_bytes.into()),
            ("lut_bytes", report.image.lut_bytes.into()),
            ("params_bytes", report.image.params_bytes.into()),
            ("texture_copies", report.image.texture_copies.into()),
            ("staged_texture_bytes", report.image.staged_texture_bytes.into()),
            ("textures_created", report.image.textures_created.into()),
            ("bind_groups_created", report.image.bind_groups_created.into()),
            ("draws", report.image.draws.into()),
        ]),
    );
    value
}

/// Run the whole correctness pass into `out_dir`.
///
/// `hold_lock` takes the shared GPU lock for the duration of the pass; the
/// caller passes `false` when an outer runner already owns it.
///
/// # Errors
///
/// A message when the lock, a render or a write fails.
pub fn run(out_dir: &Path, hold_lock: bool) -> Result<Vec<(String, Value)>, String> {
    let _lock = if hold_lock {
        Some(GpuLock::acquire("npv-driver/correctness", crate::lock::DEFAULT_WAIT)?)
    } else {
        None
    };
    // Transparent canvas: the Agg oracle renders on a fully transparent
    // figure, so both arms must start from the same empty pixel.
    let mut renderer = gx::renderer(WIDTH, HEIGHT, [0, 0, 0, 0])?;
    eprintln!("renderer identity: {:?}", renderer.info());
    let mut summary = Vec::new();
    for scene in correctness_scenes() {
        let dir = out_dir.join(&scene.name);
        let rendered = render_scene(&mut renderer, &scene)?;
        write_scene(&dir, &scene, &rendered)?;
        let mut entry = Value::object([
            ("scene", scene.name.as_str().into()),
            ("gx", Value::Str(dir.join("gx.png").display().to_string())),
        ]);
        entry.set("report", report_value(&rendered.report));
        summary.push((scene.name.clone(), entry));
        println!("rendered {}", scene.name);
    }
    Ok(summary)
}
