//! Multi-run / multi-line Round workload probe.
//!
//! This experiment caller reuses the product `OffscreenRenderer` and its
//! render-target completion endpoint. It does not read pixels. Each input
//! line may contain non-finite break points; the probe draws all lines in one
//! frame so the per-run Round draw count is exercised.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, LineCap, LineJoin, LineView};
use matplotlib_gx_core::render::{
    Antialiasing, LineRenderRequest, OffscreenRenderer, RendererConfig,
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

const ENDPOINT: &str = "update_and_draw_to_render_target_completion";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema_version: u32,
    mode: String,
    warmup_frames: usize,
    measured_frames: usize,
    views: Vec<[f64; 4]>,
    width_points: f64,
    cap: String,
    join: String,
    lines: Vec<InputLine>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputLine {
    id: u64,
    points: Vec<[Coord; 2]>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Coord {
    Number(f64),
    Text(String),
}

fn coordinate(value: &Coord) -> Result<f64, Box<dyn Error>> {
    match value {
        Coord::Number(value) => Ok(*value),
        Coord::Text(text) => match text.as_str() {
            "nan" => Ok(f64::NAN),
            "inf" => Ok(f64::INFINITY),
            "-inf" => Ok(f64::NEG_INFINITY),
            other => Err(format!("unknown coordinate token: {other}").into()),
        },
    }
}

fn parse_cap(value: &str) -> Result<LineCap, Box<dyn Error>> {
    match value {
        "butt" => Ok(LineCap::Butt),
        "square" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(format!("unknown cap: {other}").into()),
    }
}

fn parse_join(value: &str) -> Result<LineJoin, Box<dyn Error>> {
    match value {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(format!("unknown join: {other}").into()),
    }
}

fn finite_runs(points: &[[Coord; 2]]) -> usize {
    let mut runs = 0;
    let mut in_run = false;
    for point in points {
        let finite = point
            .iter()
            .all(|value| coordinate(value).is_ok_and(f64::is_finite));
        if finite && !in_run {
            runs += 1;
        }
        in_run = finite;
    }
    runs
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.len() != 2 {
        return Err("usage: round-multi <input.json> <new-output.json>".into());
    }
    let bytes = fs::read(&arguments[0])?;
    let input: Input = serde_json::from_slice(&bytes)?;
    if input.schema_version != 1
        || !matches!(input.mode.as_str(), "static" | "pan")
        || input.warmup_frames == 0
        || input.measured_frames < 20
        || input.views.len() != input.warmup_frames + input.measured_frames
        || input.lines.is_empty()
        || !input.width_points.is_finite()
        || input.width_points <= 0.0
    {
        return Err("invalid round-multi workload".into());
    }
    let cap = parse_cap(&input.cap)?;
    let join = parse_join(&input.join)?;
    let appearance = LineAppearance {
        cap,
        join,
        miter_limit: 4.0,
    };
    appearance.validate()?;

    let mut expected_runs = 0_usize;
    let mut lines = Vec::with_capacity(input.lines.len());
    for spec in &input.lines {
        let points = spec
            .points
            .iter()
            .map(|point| Ok([coordinate(&point[0])?, coordinate(&point[1])?]))
            .collect::<Result<Vec<[f64; 2]>, Box<dyn Error>>>()?;
        expected_runs += finite_runs(&spec.points);
        lines.push(Line2D::new(
            LineId::new(spec.id),
            LineData::from_points(points),
            LineStyle {
                color: [0.0, 0.0, 0.0, 1.0],
                width_points: input.width_points,
                visible: true,
            },
        )?);
    }

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 480,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let mut samples = Vec::with_capacity(input.measured_frames);
    let mut work = Vec::with_capacity(input.measured_frames);
    for (index, ranges) in input.views.iter().enumerate() {
        let started = Instant::now();
        let view = LineView::from_ranges(
            [ranges[0], ranges[1]],
            [ranges[2], ranges[3]],
            [640.0, 480.0],
            100.0,
        )?;
        let requests: Vec<_> = lines
            .iter()
            .map(|line| LineRenderRequest {
                line,
                view,
                appearance,
                dash: None,
            })
            .collect();
        renderer.draw_frame(&requests)?;
        renderer.wait_for_last_draw(Duration::from_secs(10))?;
        let elapsed = u64::try_from(started.elapsed().as_nanos())?;
        if index >= input.warmup_frames {
            let stats = renderer
                .last_line_stats()
                .ok_or("line stats missing after draw")?;
            if stats.point_upload_bytes != 0
                || stats.run_id_upload_bytes != 0
                || stats.data_point_scans != 0
                || stats.buffer_creations != 0
            {
                return Err("steady-state work gate violated".into());
            }
            samples.push(elapsed);
            work.push(json!({
                "point_count": stats.point_count,
                "draw_calls": stats.draw_calls,
                "segment_vertex_count": stats.segment_vertex_count,
                "join_vertex_count": stats.join_vertex_count,
                "disc_vertex_count": stats.disc_vertex_count,
                "disc_draw_calls": stats.disc_draw_calls,
                "vertices": stats.segment_vertex_count + stats.join_vertex_count + stats.disc_vertex_count,
                "point_upload_bytes": stats.point_upload_bytes,
                "data_point_scans": stats.data_point_scans,
                "pixel_readback_bytes": 0,
                "readback_calls": 0,
            }));
        }
    }
    let info = renderer.info();
    let query = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
    let rss = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()?;
    if !rss.status.success() {
        return Err("peak RSS query failed".into());
    }
    let peak_rss_bytes: u64 = String::from_utf8(rss.stdout)?.trim().parse()?;
    let output = json!({
        "schema_version": 1,
        "input_sha256": format!("{:x}", Sha256::digest(&bytes)),
        "endpoint": ENDPOINT,
        "appearance": {"cap": input.cap, "join": input.join, "width_points": input.width_points},
        "line_count": input.lines.len(),
        "expected_runs": expected_runs,
        "samples_ns": samples,
        "work": work,
        "pixel_readback_bytes": 0,
        "readback_calls": 0,
        "peak_rss_bytes": peak_rss_bytes,
        "identity": {
            "adapter": info.adapter,
            "backend": info.backend,
            "device_type": info.device_type,
            "driver": info.driver,
            "format": info.format,
            "sample_count": info.sample_count,
            "release": true
        }
    });
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(PathBuf::from(&arguments[1]))?;
    file.write_all(&serde_json::to_vec_pretty(&output)?)?;
    Ok(())
}
