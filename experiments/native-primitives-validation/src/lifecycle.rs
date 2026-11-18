//! Lifecycle mode: the resource sequence the task book fixes.
//!
//! create -> 200 stable frames -> grow -> delete half -> reuse slot -> cancel a
//! frame -> legal recovery -> resize small/large/small -> release the renderer.
//!
//! Every stage records the product counters it can observe and `null` for the
//! ones the product does not expose. A `null` is never written as zero.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use matplotlib_gx_core::render::primitives::fill::{FillMesh, FillScene, FillStyle};
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, Origin,
};
use matplotlib_gx_core::render::primitives::marker::{
    MarkerColor, MarkerDraw, MarkerGeometry, MarkerHandle, MarkerScene, MarkerShape, MarkerStyle,
};
use matplotlib_gx_core::render::{OffscreenRenderer, SceneFrame, SceneItem};
use matplotlib_gx_core::solve::LinearTransform;

use crate::gx;
use crate::json::Value;
use crate::lock::GpuLock;
use crate::{HEIGHT, WIDTH};

/// Which primitive family the lifecycle sequence drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// Marker collections.
    Marker,
    /// Fill meshes.
    Fill,
    /// One image.
    Image,
    /// Every primitive at once.
    Mixed,
}

impl Family {
    /// Stable name for evidence files.
    pub fn name(self) -> &'static str {
        match self {
            Self::Marker => "marker",
            Self::Fill => "fill",
            Self::Image => "image",
            Self::Mixed => "mixed",
        }
    }
}

struct State {
    markers: MarkerScene,
    marker_handles: Vec<MarkerHandle>,
    marker_draws: Vec<MarkerDraw>,
    fills: FillScene,
    fill_handles: Vec<matplotlib_gx_core::render::primitives::fill::FillHandle>,
    images: ImageScene,
    image_handles: Vec<matplotlib_gx_core::render::primitives::image::ImageHandle>,
    image_draws: Vec<ImageDraw>,
    order: Vec<SceneItem>,
    view: LinearTransform,
}

fn square(x: f64, y: f64, size: f64) -> Result<FillMesh, String> {
    FillMesh::polygon(&[
        [x, y],
        [x + size, y],
        [x + size, y + size],
        [x, y + size],
    ])
    .map_err(|e| format!("fill mesh: {e}"))
}

fn image_style() -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Upper,
        lut: gx::ramp_lut(8),
    }
}

fn marker_geometry() -> MarkerGeometry {
    MarkerGeometry {
        shape: MarkerShape::Circle,
        size: 36.0,
        dpi: crate::DPI,
    }
}

fn build(family: Family, count: usize) -> Result<State, String> {
    let mut markers = MarkerScene::new();
    let mut marker_handles = Vec::new();
    let mut marker_draws = Vec::new();
    let mut fills = FillScene::new();
    let mut fill_handles = Vec::new();
    let mut images = ImageScene::new();
    let mut image_handles = Vec::new();
    let mut image_draws = Vec::new();
    let mut order = Vec::new();

    if matches!(family, Family::Marker | Family::Mixed) {
        for index in 0..count {
            let x = 40.0 + (index % 16) as f64 * 45.0;
            let y = 40.0 + (index / 16) as f64 * 45.0;
            let handle = markers
                .insert(
                    vec![[x, y], [x + 8.0, y + 8.0]],
                    marker_geometry(),
                    MarkerStyle::filled(MarkerColor::new(30, 120, 200, 200)),
                )
                .map_err(|e| format!("marker insert: {e}"))?;
            marker_handles.push(handle);
            marker_draws.push(MarkerDraw::new());
            order.push(SceneItem::Marker(handle));
        }
    }
    if matches!(family, Family::Fill | Family::Mixed) {
        for index in 0..count {
            let x = 20.0 + (index % 10) as f64 * 76.0;
            let y = 20.0 + (index / 10) as f64 * 56.0;
            let handle = fills
                .insert(
                    square(x, y, 48.0)?,
                    FillStyle {
                        color: [30, 120, 200, 160],
                        clip: None,
                    },
                )
                .map_err(|e| format!("fill insert: {e}"))?;
            fill_handles.push(handle);
            order.push(SceneItem::Fill(handle));
        }
    }
    if matches!(family, Family::Image | Family::Mixed) {
        let side = 256_u32;
        let handle = images
            .insert(
                (side, side),
                ImageData::Scalar(crate::scenes::field(side, side, 7)),
                image_style(),
            )
            .map_err(|e| format!("image insert: {e}"))?;
        image_handles.push(handle);
        image_draws.push(ImageDraw::new([0.0, 400.0, 0.0, 400.0]));
        order.insert(0, SceneItem::Image(0));
    }

    let view = LinearTransform::new(
        [0.0, f64::from(WIDTH)],
        [0.0, f64::from(HEIGHT)],
        [f64::from(WIDTH), f64::from(HEIGHT)],
    )
    .map_err(|e| format!("view: {e}"))?;

    Ok(State {
        markers,
        marker_handles,
        marker_draws,
        fills,
        fill_handles,
        images,
        image_handles,
        image_draws,
        order,
        view,
    })
}

fn frame(state: &State) -> SceneFrame<'_> {
    let mut scene_frame = SceneFrame::new(state.view, &state.order);
    scene_frame.markers = &state.markers;
    scene_frame.marker_order = &state.marker_handles;
    scene_frame.marker_draws = &state.marker_draws;
    scene_frame.fills = &state.fills;
    scene_frame.images = &state.images;
    scene_frame.image_order = &state.image_handles;
    scene_frame.image_draws = &state.image_draws;
    scene_frame
}

fn stage(name: &str, report: &matplotlib_gx_core::render::SceneReport) -> Value {
    Value::object([
        ("stage", name.into()),
        ("marker_collections", report.marker.collections.into()),
        ("marker_points_scanned", report.marker.points_scanned.into()),
        ("marker_point_bytes", report.marker.point_bytes.into()),
        ("marker_buffer_creations", report.marker.buffer_creations.into()),
        ("marker_bind_group_creations", report.marker.bind_group_creations.into()),
        ("marker_draws", report.marker.draws.into()),
        ("fill_geometry_bytes", report.fill.geometry_bytes.into()),
        ("fill_parameter_bytes", report.fill.parameter_bytes.into()),
        ("fill_buffer_creations", report.fill.buffer_creations.into()),
        ("fill_bind_group_creations", report.fill.bind_group_creations.into()),
        ("fill_draws", report.fill.draws.into()),
        ("image_matrix_bytes", report.image.matrix_bytes.into()),
        ("image_lut_bytes", report.image.lut_bytes.into()),
        ("image_params_bytes", report.image.params_bytes.into()),
        ("image_texture_copies", report.image.texture_copies.into()),
        ("image_textures_created", report.image.textures_created.into()),
        ("image_bind_groups_created", report.image.bind_groups_created.into()),
        ("image_draws", report.image.draws.into()),
        ("submits", report.depth.submits.into()),
        ("color_passes", report.depth.color_passes.into()),
        ("target_bytes", report.depth.target_bytes.into()),
        ("prepare_ns", (report.cpu.prepare.as_nanos() as u64).into()),
        ("encode_ns", (report.cpu.encode.as_nanos() as u64).into()),
        ("submit_ns", (report.cpu.submit.as_nanos() as u64).into()),
        ("process_memory_bytes", Value::Null),
    ])
}

fn draw(
    renderer: &mut OffscreenRenderer,
    state: &State,
    label: &str,
) -> Result<matplotlib_gx_core::render::SceneReport, String> {
    let report = renderer
        .draw_scene_depth(frame(state))
        .map_err(|e| format!("{label} draw: {e}"))?;
    renderer
        .wait_for_last_draw(Duration::from_secs(60))
        .map_err(|e| format!("{label} wait: {e}"))?;
    Ok(report)
}

/// Run one family's lifecycle sequence.
fn run_family(family: Family, raw: &mut std::fs::File) -> Result<Vec<Value>, String> {
    let mut stages = Vec::new();
    let mut renderer = gx::renderer(WIDTH, HEIGHT, [255, 255, 255, 255])?;
    let mut state = build(family, 32)?;

    let first = draw(&mut renderer, &state, "create")?;
    stages.push(stage("create", &first));

    let mut last = first;
    for _ in 0..200 {
        last = draw(&mut renderer, &state, "stable")?;
    }
    stages.push(stage("stable-200", &last));

    // Grow to 64 objects of the same family.
    state = build(family, 64)?;
    let grow = draw(&mut renderer, &state, "grow")?;
    stages.push(stage("grow", &grow));

    // Delete every second object and drop it from the frame order.
    let mut dead_markers: Vec<MarkerHandle> = Vec::new();
    for index in (0..state.marker_handles.len()).step_by(2) {
        let handle = state.marker_handles[index];
        state
            .markers
            .remove(handle)
            .map_err(|e| format!("marker remove: {e}"))?;
        dead_markers.push(handle);
    }
    let mut dead_fills = Vec::new();
    for index in (0..state.fill_handles.len()).step_by(2) {
        let handle = state.fill_handles[index];
        state
            .fills
            .remove(handle)
            .map_err(|e| format!("fill remove: {e}"))?;
        dead_fills.push(handle);
    }
    state
        .marker_handles
        .retain(|handle| !dead_markers.contains(handle));
    state
        .fill_handles
        .retain(|handle| !dead_fills.contains(handle));
    state.order.retain(|item| match item {
        SceneItem::Marker(handle) => !dead_markers.contains(handle),
        SceneItem::Fill(handle) => !dead_fills.contains(handle),
        _ => true,
    });
    state.marker_draws = vec![MarkerDraw::new(); state.marker_handles.len()];
    let delete_half = draw(&mut renderer, &state, "delete-half")?;
    stages.push(stage("delete-half", &delete_half));

    // Reuse the first freed slot with a fresh collection.
    if let Some(old) = dead_markers.first().copied() {
        let handle = state
            .markers
            .insert(
                vec![[400.0, 300.0], [420.0, 320.0]],
                MarkerGeometry {
                    shape: MarkerShape::Square,
                    size: 64.0,
                    dpi: crate::DPI,
                },
                MarkerStyle::filled(MarkerColor::new(200, 60, 40, 255)),
            )
            .map_err(|e| format!("marker reuse: {e}"))?;
        let reused_same_slot = handle.slot() == old.slot();
        let new_generation = handle.generation_key() != old.generation_key();
        let stale_rejected = state.markers.points(old).is_err();
        state.marker_handles.push(handle);
        state.marker_draws.push(MarkerDraw::new());
        state.order.push(SceneItem::Marker(handle));
        let reuse = draw(&mut renderer, &state, "reuse")?;
        let mut entry = stage("reuse-slot", &reuse);
        entry.set("reused_same_slot", reused_same_slot.into());
        entry.set("new_generation", new_generation.into());
        entry.set("stale_handle_rejected", stale_rejected.into());
        stages.push(entry);
    }

    // Cancel a frame with a handle from another scene, then recover.
    let mut foreign_scene = MarkerScene::new();
    let foreign = foreign_scene
        .insert(
            vec![[10.0, 10.0]],
            marker_geometry(),
            MarkerStyle::filled(MarkerColor::new(0, 255, 0, 255)),
        )
        .map_err(|e| format!("foreign insert: {e}"))?;
    let bad_handles = [foreign];
    let bad_draws = [MarkerDraw::new()];
    let bad_order = [SceneItem::Marker(foreign)];
    let mut bad_frame = SceneFrame::new(state.view, &bad_order);
    bad_frame.markers = &state.markers;
    bad_frame.marker_order = &bad_handles;
    bad_frame.marker_draws = &bad_draws;
    let rejected = renderer.draw_scene_depth(bad_frame).is_err();
    stages.push(Value::object([
        ("stage", "cancel-frame".into()),
        ("rejected", rejected.into()),
    ]));

    let recovery = draw(&mut renderer, &state, "recovery")?;
    stages.push(stage("recovery", &recovery));

    // Resize small -> large -> original, each on a renderer of that size.
    for (label, width, height) in [
        ("resize-small", 400_u32, 300_u32),
        ("resize-large", 1200, 900),
        ("resize-original", WIDTH, HEIGHT),
    ] {
        let mut resized = gx::renderer(width, height, [255, 255, 255, 255])?;
        let report = draw(&mut resized, &state, label)?;
        let mut entry = stage(label, &report);
        entry.set("width", width.into());
        entry.set("height", height.into());
        stages.push(entry);
    }

    drop(renderer);
    stages.push(Value::object([
        ("stage", "release".into()),
        ("released", true.into()),
    ]));

    for entry in &stages {
        let mut line = entry.clone();
        line.set("family", family.name().into());
        writeln!(raw, "{}", line.to_json()).map_err(|e| e.to_string())?;
    }

    // A second renderer must not inherit the first one's resources.
    let mut other = gx::renderer(WIDTH, HEIGHT, [255, 255, 255, 255])?;
    let isolated = draw(&mut other, &state, "second-renderer")?;
    let mut entry = stage("second-renderer", &isolated);
    entry.set("family", family.name().into());
    stages.push(entry);

    Ok(stages)
}

/// Run every family's lifecycle sequence into `out_dir`.
///
/// # Errors
///
/// A message when the lock, a render or a write fails.
pub fn run(out_dir: &Path, hold_lock: bool) -> Result<(), String> {
    let _lock = if hold_lock {
        Some(GpuLock::acquire("npv-driver/lifecycle", crate::lock::DEFAULT_WAIT)?)
    } else {
        None
    };
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let raw_path = out_dir.join("raw.jsonl");
    let mut raw = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&raw_path)
        .map_err(|e| e.to_string())?;
    let mut all = Vec::new();
    for family in [Family::Marker, Family::Fill, Family::Image, Family::Mixed] {
        let stages = run_family(family, &mut raw)?;
        println!("lifecycle {}", family.name());
        all.extend(stages);
    }
    std::fs::write(
        out_dir.join("summary.json"),
        Value::Array(all).to_json_pretty(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
