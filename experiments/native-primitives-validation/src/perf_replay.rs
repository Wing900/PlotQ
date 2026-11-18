//! Replay the frozen frame manifest and time update-to-completion.
//!
//! The manifest is produced by `build_perf_manifest.py` and carries one
//! absolute state per frame. The Agg arm reads the same file, so both arms
//! replay identical work: this module never derives a mutation from a frame
//! index, it applies the entry it is given.
//!
//! Endpoint: the clock starts before the setter call and stops after
//! `wait_for_last_draw` returns, so model update, prepare, encode, submit and
//! GPU completion are all inside the measurement. Agg measures the same span,
//! from before its setters to `canvas.draw()` returning.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, Origin, TexelRect,
};
use matplotlib_gx_core::render::primitives::marker::{
    MarkerColor, MarkerDraw, MarkerGeometry, MarkerShape, MarkerStyle,
};
use matplotlib_gx_core::render::{OffscreenRenderer, SceneFrame, SceneItem};
use matplotlib_gx_core::solve::LinearTransform;

use crate::gx;
use crate::json::Value;
use crate::scenes::LUT_BINS;
use crate::{HEIGHT, WIDTH, ns_since};

/// One replayed frame: the absolute state plus its recorded identity.
struct FrameEntry {
    frame: u64,
    measured: bool,
    sha: String,
    state: Value,
}

/// One workload block of one scene.
struct WorkloadBlock {
    workload: String,
    frames: Vec<FrameEntry>,
}

/// One scene of the manifest.
struct SceneBlock {
    scene: String,
    kind: String,
    side: u32,
    size: f64,
    rgba: [u8; 4],
    offsets: Vec<[f64; 2]>,
    data: Vec<f32>,
    workloads: Vec<WorkloadBlock>,
}

fn as_object<'a>(value: &'a Value, key: &str) -> Result<&'a Value, String> {
    value
        .get(key)
        .ok_or_else(|| format!("manifest entry missing {key}"))
}

fn as_f64(value: &Value) -> Result<f64, String> {
    value.as_f64().ok_or_else(|| "expected a number".to_owned())
}

fn parse_offsets(value: &Value) -> Result<Vec<[f64; 2]>, String> {
    let items = value.as_array().ok_or("offsets must be an array")?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let pair = item.as_array().ok_or("offset must be an array")?;
        if pair.len() < 2 {
            return Err("offset needs two components".to_owned());
        }
        out.push([as_f64(&pair[0])?, as_f64(&pair[1])?]);
    }
    Ok(out)
}

fn parse_data(value: &Value) -> Result<Vec<f32>, String> {
    let items = value.as_array().ok_or("data must be an array")?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(as_f64(item)? as f32);
    }
    Ok(out)
}

fn parse_manifest(path: &Path) -> Result<Vec<SceneBlock>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let root = crate::json::parse(&text).map_err(|error| format!("manifest parse: {error}"))?;
    let scenes = as_object(&root, "scenes")?
        .as_array()
        .ok_or("scenes must be an array")?;

    let mut out = Vec::with_capacity(scenes.len());
    for scene in scenes {
        let kind = as_object(scene, "kind")?
            .as_str()
            .ok_or("kind must be a string")?
            .to_owned();
        let blocks = as_object(scene, "workloads")?
            .as_array()
            .ok_or("workloads must be an array")?;
        let mut workloads = Vec::with_capacity(blocks.len());
        for block in blocks {
            let frames_raw = as_object(block, "frames")?
                .as_array()
                .ok_or("frames must be an array")?;
            let mut frames = Vec::with_capacity(frames_raw.len());
            for entry in frames_raw {
                frames.push(FrameEntry {
                    frame: as_f64(as_object(entry, "frame")?)? as u64,
                    measured: as_object(entry, "measured")?
                        .as_bool()
                        .unwrap_or(false),
                    sha: as_object(entry, "sha")?
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    state: entry.clone(),
                });
            }
            workloads.push(WorkloadBlock {
                workload: as_object(block, "workload")?
                    .as_str()
                    .ok_or("workload must be a string")?
                    .to_owned(),
                frames,
            });
        }

        let side = scene
            .get("side")
            .and_then(Value::as_f64)
            .map_or(0, |value| value as u32);
        let data = match scene.get("data") {
            Some(value) => parse_data(value)?,
            None => Vec::new(),
        };
        let offsets = match scene.get("offsets") {
            Some(value) => parse_offsets(value)?,
            None => Vec::new(),
        };
        let rgba = match scene.get("rgba") {
            Some(value) => {
                let items = value.as_array().ok_or("rgba must be an array")?;
                let mut out = [0u8; 4];
                for (index, slot) in out.iter_mut().enumerate() {
                    *slot = items
                        .get(index)
                        .and_then(Value::as_f64)
                        .map_or(0, |v| v as u8);
                }
                out
            }
            None => [30, 120, 200, 200],
        };

        out.push(SceneBlock {
            scene: as_object(scene, "scene")?
                .as_str()
                .ok_or("scene must be a string")?
                .to_owned(),
            kind,
            side,
            size: scene.get("size").and_then(Value::as_f64).unwrap_or(25.0),
            rgba,
            offsets,
            data,
            workloads,
        });
    }
    Ok(out)
}

/// Transform limits from a frame entry, falling back to the whole canvas.
fn limits(entry: &Value, fallback: [f64; 2], key: &str) -> [f64; 2] {
    match entry.get(key) {
        Some(value) => {
            let items = value.as_array().unwrap_or(&[]);
            if items.len() >= 2 {
                let low = items[0].as_f64().unwrap_or(fallback[0]);
                let high = items[1].as_f64().unwrap_or(fallback[1]);
                return [low, high];
            }
            fallback
        }
        None => fallback,
    }
}

fn transform(x: [f64; 2], y: [f64; 2]) -> Result<LinearTransform, String> {
    LinearTransform::new(x, y, [f64::from(WIDTH), f64::from(HEIGHT)])
        .map_err(|error| format!("view: {error}"))
}

/// Run one workload block of one marker scene.
fn replay_markers(
    renderer: &mut OffscreenRenderer,
    scene: &SceneBlock,
    block: &WorkloadBlock,
    round: u64,
    order: &str,
    raw: &mut std::fs::File,
) -> Result<usize, String> {
    let mut markers = matplotlib_gx_core::render::primitives::marker::MarkerScene::new();
    let handle = markers
        .insert(
            scene.offsets.clone(),
            MarkerGeometry {
                shape: MarkerShape::Circle,
                size: scene.size,
                dpi: crate::DPI,
            },
            MarkerStyle::filled(MarkerColor::new(
                scene.rgba[0], scene.rgba[1], scene.rgba[2], scene.rgba[3],
            )),
        )
        .map_err(|error| format!("marker insert: {error}"))?;
    let handles = [handle];
    let draws = [MarkerDraw::new()];
    let order_items = [SceneItem::Marker(handle)];

    // The live point array the `offset_delta` rule evolves. It starts from the
    // scene's base offsets, exactly like the Agg arm's copy.
    let mut live_offsets = scene.offsets.clone();
    let mut measured = 0usize;

    for entry in &block.frames {
        let update_start = Instant::now();

        if let Some(value) = entry.state.get("offset_delta") {
            let items = value.as_array().ok_or("offset_delta must be an array")?;
            if items.len() >= 2 {
                let index = items[0].as_f64().unwrap_or(0.0) as usize;
                let delta = items[1].as_f64().unwrap_or(0.0);
                if let Some(point) = live_offsets.get_mut(index) {
                    point[0] += delta;
                    markers
                        .set_positions(handle, live_offsets.clone())
                        .map_err(|error| format!("marker set_positions: {error}"))?;
                }
            }
        }
        if let Some(value) = entry.state.get("size") {
            let size = value.as_f64().ok_or("size must be a number")?;
            markers
                .set_geometry(
                    handle,
                    MarkerGeometry {
                        shape: MarkerShape::Circle,
                        size,
                        dpi: crate::DPI,
                    },
                )
                .map_err(|error| format!("marker set_geometry: {error}"))?;
        }
        if let Some(value) = entry.state.get("face") {
            let items = value.as_array().ok_or("face must be an array")?;
            let mut rgba = [0u8; 4];
            for (index, slot) in rgba.iter_mut().enumerate() {
                *slot = items
                    .get(index)
                    .and_then(Value::as_f64)
                    .map_or(0, |v| v as u8);
            }
            markers
                .set_style(
                    handle,
                    MarkerStyle::filled(MarkerColor::new(rgba[0], rgba[1], rgba[2], rgba[3])),
                )
                .map_err(|error| format!("marker set_style: {error}"))?;
        }

        let x = limits(&entry.state, [0.0, f64::from(WIDTH)], "xlim");
        let y = limits(&entry.state, [0.0, f64::from(HEIGHT)], "ylim");
        let view = transform(x, y)?;

        let mut frame = SceneFrame::new(view, &order_items);
        frame.markers = &markers;
        frame.marker_order = &handles;
        frame.marker_draws = &draws;
        renderer
            .draw_scene_depth(frame)
            .map_err(|error| format!("draw: {error}"))?;
        renderer
            .wait_for_last_draw(Duration::from_secs(60))
            .map_err(|error| format!("wait: {error}"))?;

        let elapsed = ns_since(update_start);
        if !entry.measured {
            continue;
        }
        measured += 1;
        write_sample(raw, &scene.scene, &block.workload, round, order, entry, elapsed)?;
    }
    Ok(measured)
}

/// Run one workload block of one image scene.
fn replay_images(
    renderer: &mut OffscreenRenderer,
    scene: &SceneBlock,
    block: &WorkloadBlock,
    round: u64,
    order: &str,
    raw: &mut std::fs::File,
) -> Result<usize, String> {
    let side = scene.side;
    let mut images = ImageScene::new();
    let style = image_style();
    let handle = images
        .insert(
            (side, side),
            ImageData::Scalar(scene.data.clone()),
            style.clone(),
        )
        .map_err(|error| format!("image insert: {error}"))?;
    let handles = [handle];
    let mut draw = ImageDraw::new([0.0, f64::from(side), 0.0, f64::from(side)]);
    let order_items = [SceneItem::Image(0)];

    let mut measured = 0usize;

    for entry in &block.frames {
        let update_start = Instant::now();

        if let Some(value) = entry.state.get("vmin") {
            let vmin = value.as_f64().ok_or("vmin must be a number")?;
            let vmax = entry
                .state
                .get("vmax")
                .and_then(Value::as_f64)
                .ok_or("vmax must be a number")?;
            let mut next = style.clone();
            next.vmin = vmin;
            next.vmax = vmax;
            images
                .set_style(handle, next)
                .map_err(|error| format!("image set_style: {error}"))?;
        }
        if let Some(value) = entry.state.get("roll") {
            let shift = value.as_f64().unwrap_or(0.0) as usize;
            let total = scene.data.len();
            if total > 0 {
                let offset = shift % total;
                let mut rotated = Vec::with_capacity(total);
                rotated.extend_from_slice(&scene.data[offset..]);
                rotated.extend_from_slice(&scene.data[..offset]);
                images
                    .set_data(handle, (side, side), ImageData::Scalar(rotated))
                    .map_err(|error| format!("image set_data: {error}"))?;
            }
        }
        if let Some(value) = entry.state.get("region") {
            let items = value.as_array().ok_or("region must be an array")?;
            if items.len() >= 4 {
                let row = items[0].as_f64().unwrap_or(0.0) as u32;
                let column = items[1].as_f64().unwrap_or(0.0) as u32;
                let height = items[2].as_f64().unwrap_or(0.0) as u32;
                let width = items[3].as_f64().unwrap_or(0.0) as u32;
                let region = TexelRect {
                    x0: column,
                    y0: row,
                    x1: column + width,
                    y1: row + height,
                };
                let values = entry
                    .state
                    .get("values")
                    .map(parse_data)
                    .transpose()?
                    .unwrap_or_default();
                images
                    .update_region(handle, region, ImageData::Scalar(values))
                    .map_err(|error| format!("image update_region: {error}"))?;
            }
        }

        let x = limits(
            &entry.state,
            [0.0, f64::from(side.max(1))],
            "xlim",
        );
        let y = limits(
            &entry.state,
            [0.0, f64::from(side.max(1))],
            "ylim",
        );
        draw.extent = [x[0], x[1], y[0], y[1]];
        let draws = [draw];
        let view = transform(x, y)?;

        let mut frame = SceneFrame::new(view, &order_items);
        frame.images = &images;
        frame.image_order = &handles;
        frame.image_draws = &draws;
        renderer
            .draw_scene_depth(frame)
            .map_err(|error| format!("draw: {error}"))?;
        renderer
            .wait_for_last_draw(Duration::from_secs(60))
            .map_err(|error| format!("wait: {error}"))?;

        let elapsed = ns_since(update_start);
        if !entry.measured {
            continue;
        }
        measured += 1;
        write_sample(raw, &scene.scene, &block.workload, round, order, entry, elapsed)?;
    }
    Ok(measured)
}

fn write_sample(
    raw: &mut std::fs::File,
    scene: &str,
    workload: &str,
    round: u64,
    order: &str,
    entry: &FrameEntry,
    elapsed_ns: u64,
) -> Result<(), String> {
    let record = Value::object([
        ("scene", Value::Str(scene.to_owned())),
        ("workload", Value::Str(workload.to_owned())),
        ("round", Value::from(round)),
        ("order", Value::Str(order.to_owned())),
        ("frame", Value::from(entry.frame)),
        ("input_sha", Value::Str(entry.sha.clone())),
        ("update_to_completion_ns", Value::from(elapsed_ns)),
    ]);
    writeln!(raw, "{}", record.to_json())
        .map_err(|error| format!("write sample: {error}"))
}

fn image_style() -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Upper,
        lut: gx::ramp_lut(LUT_BINS),
    }
}

/// Replay every scene of the manifest for one round and one arm order.
pub fn run(manifest: &Path, round: u64, order: &str, out: &Path) -> Result<(), String> {
    let scenes = parse_manifest(manifest)?;
    let mut renderer = gx::renderer(WIDTH, HEIGHT, [255, 255, 255, 255])?;

    let raw_path = out.join("gx.jsonl");
    let mut raw = std::fs::File::create(&raw_path)
        .map_err(|error| format!("cannot create {}: {error}", raw_path.display()))?;

    let mut total = 0usize;
    for scene in &scenes {
        for block in &scene.workloads {
            let measured = if scene.kind == "marker" {
                replay_markers(&mut renderer, scene, block, round, order, &mut raw)?
            } else {
                replay_images(&mut renderer, scene, block, round, order, &mut raw)?
            };
            total += measured;
        }
    }
    println!(
        "gx round {round} ({order}): {total} measured frames -> {}",
        raw_path.display()
    );
    Ok(())
}
