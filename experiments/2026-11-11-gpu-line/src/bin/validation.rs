//! GPU line validation renderer for the shared JSON case manifest.
//!
//! This is an experiment caller. It reuses line objects across frames to
//! exercise data updates, reuses the offscreen renderer for view changes, and
//! recreates the target for size changes. Every frame is explicitly read back
//! and written as a candidate PNG.

use std::collections::HashMap;
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::line::{
    LineAppearance, LineCap, LineDrawStats, LineJoin, LineView,
};
use matplotlib_gx_core::render::{
    Antialiasing, LineRenderRequest, OffscreenRenderer, RenderOptions,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tiny_skia::{IntSize, Pixmap};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Debug, Deserialize, Serialize)]
struct Manifest {
    schema_version: u32,
    cases: Vec<Case>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Case {
    id: String,
    frames: Vec<Frame>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Frame {
    width: u32,
    height: u32,
    dpi: f64,
    background: [u8; 4],
    x_range: [f64; 2],
    y_range: [f64; 2],
    lines: Vec<LineSpec>,
    #[serde(default)]
    rois: Vec<Roi>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct Roi {
    name: String,
    bounds: [u32; 4],
    invariant: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct LineSpec {
    id: u64,
    color: [f32; 4],
    width_points: f64,
    cap: String,
    join: String,
    miter_limit: f32,
    visible: bool,
    points: Vec<Option<[Option<Coord>; 2]>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
enum Coord {
    Number(f64),
    Text(String),
}

struct LineState {
    line: Line2D,
    data: Vec<[f64; 2]>,
    style: LineStyle,
}

#[derive(Clone, Copy, PartialEq)]
struct RendererKey {
    width: u32,
    height: u32,
    background: [u8; 4],
}

fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let manifest_path = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: gx-line-validation <cases.json> <new-run-dir>")?,
    );
    let run_dir = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: gx-line-validation <cases.json> <new-run-dir>")?,
    );
    if arguments.next().is_some() {
        return Err("unexpected extra arguments".into());
    }
    if run_dir.exists() {
        return Err(format!("run directory already exists: {}", run_dir.display()).into());
    }
    fs::create_dir_all(&run_dir)?;
    let manifest_bytes = fs::read(&manifest_path)?;
    let manifest: Manifest = serde_json::from_slice(&manifest_bytes)?;
    if manifest.schema_version != 1 {
        return Err("unsupported case manifest schema".into());
    }
    write_new(
        &run_dir.join("cases.json"),
        &serde_json::to_vec_pretty(&manifest)?,
    )?;

    let mut renderer: Option<OffscreenRenderer> = None;
    let mut renderer_key: Option<RendererKey> = None;
    let mut renderer_info = serde_json::Value::Null;
    let mut cases = Vec::new();

    for (case_index, case) in manifest.cases.iter().enumerate() {
        if !safe_id(&case.id) {
            return Err(format!("unsafe case id: {}", case.id).into());
        }
        let mut states: HashMap<u64, LineState> = HashMap::new();
        let mut frame_records = Vec::new();
        for (frame_index, frame) in case.frames.iter().enumerate() {
            let key = RendererKey {
                width: frame.width,
                height: frame.height,
                background: frame.background,
            };
            if renderer.is_none() || renderer_key != Some(key) {
                let created = OffscreenRenderer::new(RenderOptions {
                    width: frame.width,
                    height: frame.height,
                    background_srgb8: frame.background,
                    antialiasing: Antialiasing::Msaa4,
                })?;
                renderer_info = renderer_json(&created)?;
                renderer = Some(created);
                renderer_key = Some(key);
            }
            let renderer = renderer
                .as_mut()
                .ok_or("offscreen renderer was not created")?;
            update_lines(&mut states, frame, case_index)?;
            let view = LineView::from_ranges(
                frame.x_range,
                frame.y_range,
                [f64::from(frame.width), f64::from(frame.height)],
                frame.dpi,
            )?;
            let mut requests = Vec::with_capacity(frame.lines.len());
            for spec in &frame.lines {
                let line_id = line_id_for_case(case_index, spec.id);
                let state = states.get(&line_id).ok_or("line state missing")?;
                let appearance = LineAppearance {
                    cap: parse_cap(&spec.cap)?,
                    join: parse_join(&spec.join)?,
                    miter_limit: spec.miter_limit,
                };
                requests.push(LineRenderRequest {
                    line: &state.line,
                    view,
                    appearance,
                });
            }
            renderer.draw_frame(&requests)?;
            let stats = renderer
                .last_line_stats()
                .ok_or("line stats missing after draw")?;
            let image = renderer.readback()?;
            if image.width != frame.width || image.height != frame.height {
                return Err("readback size differs from target".into());
            }
            let png = encode_png(image.rgba, frame.width, frame.height)?;
            let directory = run_dir
                .join("cases")
                .join(&case.id)
                .join(format!("frame-{frame_index}"));
            fs::create_dir_all(&directory)?;
            let candidate_path = directory.join("candidate.png");
            write_new(&candidate_path, &png)?;
            write_new(
                &directory.join("frame.json"),
                &serde_json::to_vec_pretty(frame)?,
            )?;
            let record = serde_json::json!({
                "schema_version": 1,
                "case": case.id,
                "frame": frame_index,
                "width": frame.width,
                "height": frame.height,
                "dpi": frame.dpi,
                "renderer": renderer_info,
                "stats": stats_json(stats),
                "candidate_sha256": sha256(&png),
                "candidate_bytes": png.len(),
            });
            write_new(
                &directory.join("gx-render.json"),
                &serde_json::to_vec_pretty(&record)?,
            )?;
            frame_records.push(serde_json::json!({
                "frame": frame_index,
                "candidate": format!("cases/{}/frame-{frame_index}/candidate.png", case.id),
                "stats": stats_json(stats),
            }));
        }
        cases.push(serde_json::json!({
            "id": case.id,
            "frames": frame_records,
        }));
    }

    let manifest_out = serde_json::json!({
        "schema_version": 1,
        "status": "REVIEW_REQUIRED",
        "scope": "offscreen GPU line candidate generation; image thresholds are not frozen",
        "renderer": renderer_info,
        "cases": cases,
    });
    write_new(
        &run_dir.join("gx-validation.json"),
        &serde_json::to_vec_pretty(&manifest_out)?,
    )?;
    println!("wrote {} validation cases", cases.len());
    Ok(())
}

fn update_lines(
    states: &mut HashMap<u64, LineState>,
    frame: &Frame,
    case_index: usize,
) -> Result<()> {
    for spec in &frame.lines {
        let line_id = line_id_for_case(case_index, spec.id);
        let data: Vec<[f64; 2]> = spec
            .points
            .iter()
            .map(point_from_spec)
            .collect::<Result<_>>()?;
        let style = LineStyle {
            color: spec.color,
            width_points: spec.width_points,
            visible: spec.visible,
        };
        match states.get_mut(&line_id) {
            Some(state) => {
                if state.data != data || state.style != style {
                    let update = LineUpdate::new(state.line.revisions().commit)
                        .with_data(LineData::from_points(data.clone()))
                        .with_style(style);
                    state.line.commit(update)?;
                    state.data = data;
                    state.style = style;
                }
            }
            None => {
                let line = Line2D::new(
                    LineId::new(line_id),
                    LineData::from_points(data.clone()),
                    style,
                )?;
                states.insert(line_id, LineState { line, data, style });
            }
        }
    }
    Ok(())
}

fn line_id_for_case(case_index: usize, line_id: u64) -> u64 {
    (case_index as u64 + 1) * 1_000_000 + line_id
}

fn point_from_spec(point: &Option<[Option<Coord>; 2]>) -> Result<[f64; 2]> {
    match point {
        None => Ok([f64::NAN, f64::NAN]),
        Some([x, y]) => Ok([coord_value(x)?, coord_value(y)?]),
    }
}

fn coord_value(value: &Option<Coord>) -> Result<f64> {
    match value {
        None => Ok(f64::NAN),
        Some(Coord::Number(value)) => Ok(*value),
        Some(Coord::Text(text)) => match text.to_ascii_lowercase().as_str() {
            "inf" | "+inf" | "infinity" | "+infinity" => Ok(f64::INFINITY),
            "-inf" | "-infinity" => Ok(f64::NEG_INFINITY),
            "nan" => Ok(f64::NAN),
            other => Err(format!("unsupported coordinate token: {other}").into()),
        },
    }
}

fn parse_cap(value: &str) -> Result<LineCap> {
    match value {
        "butt" => Ok(LineCap::Butt),
        "square" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(format!("unsupported cap: {other}").into()),
    }
}

fn parse_join(value: &str) -> Result<LineJoin> {
    match value {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(format!("unsupported join: {other}").into()),
    }
}

fn encode_png(rgba: Vec<u8>, width: u32, height: u32) -> Result<Vec<u8>> {
    let size = IntSize::from_wh(width, height).ok_or("invalid image size")?;
    let pixmap = Pixmap::from_vec(rgba, size).ok_or("invalid RGBA image data")?;
    Ok(pixmap.encode_png()?)
}

fn renderer_json(renderer: &OffscreenRenderer) -> Result<serde_json::Value> {
    let info = renderer.info();
    Ok(serde_json::json!({
        "adapter": info.adapter,
        "backend": info.backend,
        "device_type": info.device_type,
        "driver": info.driver,
        "driver_info": info.driver_info,
        "format": info.format,
        "sample_count": info.sample_count,
        "antialiasing": info.antialiasing,
        "mapping": info.mapping,
    }))
}

fn stats_json(stats: LineDrawStats) -> serde_json::Value {
    serde_json::json!({
        "line_count": stats.line_count,
        "point_count": stats.point_count,
        "segment_vertex_count": stats.segment_vertex_count,
        "join_vertex_count": stats.join_vertex_count,
        "disc_vertex_count": stats.disc_vertex_count,
        "disc_draw_calls": stats.disc_draw_calls,
        "draw_calls": stats.draw_calls,
        "point_upload_bytes": stats.point_upload_bytes,
        "run_id_upload_bytes": stats.run_id_upload_bytes,
        "uniform_upload_bytes": stats.uniform_upload_bytes,
        "buffer_creations": stats.buffer_creations,
        "data_point_scans": stats.data_point_scans,
    })
}

fn safe_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    Ok(())
}
