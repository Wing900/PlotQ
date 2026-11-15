//! Diagnostic stage split for the render-target-completion line endpoint.
//!
//! This binary is intentionally separate from the official paired benchmark:
//! it wraps the render pass with GPU timestamps and resolves them after the
//! completion wait. It records CPU prepare, encode, submit and wait separately,
//! and never reads pixels. Probe results must not be substituted for official
//! paired samples.

use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineStyle, LineUpdate},
    render::{
        Antialiasing, CompletionTiming, LineRenderRequest, OffscreenRenderer, RendererConfig,
        primitives::stroke::{LineAppearance, LineCap, LineJoin, LineView},
    },
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{error::Error, fs, io::Write, path::PathBuf, process::Command};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema_version: u32,
    mode: String,
    warmup_frames: usize,
    measured_frames: usize,
    data: Vec<Vec<[f64; 2]>>,
    views: Vec<[f64; 4]>,
    #[serde(default = "default_cap")]
    cap: String,
    #[serde(default = "default_join")]
    join: String,
    #[serde(default = "default_width_points")]
    width_points: f64,
}

fn default_cap() -> String {
    "butt".into()
}

fn default_join() -> String {
    "bevel".into()
}

fn default_width_points() -> f64 {
    2.0
}

fn parse_cap(value: &str) -> Result<LineCap, Box<dyn Error>> {
    match value {
        "butt" => Ok(LineCap::Butt),
        "square" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(format!("unsupported cap: {other}").into()),
    }
}

fn parse_join(value: &str) -> Result<LineJoin, Box<dyn Error>> {
    match value {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(format!("unsupported join: {other}").into()),
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if !matches!(arguments.len(), 2 | 3) {
        return Err("usage: stages <input.json> <new-output.json> [repeat]".into());
    }
    let repeat: u32 = arguments
        .get(2)
        .map(|value| value.to_string_lossy().parse())
        .transpose()?
        .unwrap_or(1);
    if repeat == 0 {
        return Err("repeat must be at least one".into());
    }
    if cfg!(debug_assertions) {
        return Err("stages requires a release build".into());
    }
    let bytes = fs::read(&arguments[0])?;
    let input: Input = serde_json::from_slice(&bytes)?;
    if input.schema_version != 1
        || input.warmup_frames == 0
        || input.measured_frames < 20
        || input.data.len() != 2
        || input.data[0].len() < 2
        || input.data[0].len() != input.data[1].len()
        || !matches!(input.mode.as_str(), "static" | "pan" | "update")
        || input.views.len() != input.warmup_frames + input.measured_frames
    {
        return Err("invalid stage workload".into());
    }
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 480,
        background_srgb8: [255; 4],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    if !renderer.supports_timestamps() {
        return Err("timestamp queries are unsupported on this device".into());
    }
    let appearance = LineAppearance {
        cap: parse_cap(&input.cap)?,
        join: parse_join(&input.join)?,
        miter_limit: 4.0,
    };
    appearance.validate()?;
    let mut line = Line2D::new(
        LineId::new(1),
        LineData::from_points(input.data[0].clone()),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: input.width_points,
            visible: true,
        },
    )?;
    let mut samples = Vec::new();
    for (index, ranges) in input.views.iter().enumerate() {
        if input.mode == "update" {
            line.commit(
                LineUpdate::new(line.revisions().commit)
                    .with_data(LineData::from_points(input.data[index % 2].clone())),
            )?;
        }
        let view = LineView::from_ranges(
            [ranges[0], ranges[1]],
            [ranges[2], ranges[3]],
            [640.0, 480.0],
            100.0,
        )?;
        let timing = renderer.draw_completion_stamped_repeat(
            &[LineRenderRequest {
                line: &line,
                view,
                appearance,
                dash: None,
            }],
            repeat,
        )?;
        if index < input.warmup_frames {
            continue;
        }
        let stats = renderer.last_line_stats().ok_or("missing work counters")?;
        samples.push(sample_json(index, timing, stats));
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
        "endpoint": "update_and_draw_to_render_target_completion_stamped",
        "probe": "GPU timestamps around the render pass; timestamp resolve after the completion wait",
        "mode": input.mode,
        "appearance": {"cap": input.cap, "join": input.join, "width_points": input.width_points},
        "warmup_frames": input.warmup_frames,
        "measured_frames": input.measured_frames,
        "repeat": repeat,
        "pixel_readback_bytes": 0,
        "readback_calls": 0,
        "peak_rss_bytes": peak_rss_bytes,
        "identity": {"adapter": info.adapter, "backend": info.backend,
            "device_type": info.device_type, "driver": info.driver,
            "format": info.format, "sample_count": info.sample_count, "release": true},
        "samples": samples,
    });
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(PathBuf::from(&arguments[1]))?;
    file.write_all(&serde_json::to_vec_pretty(&output)?)?;
    println!("wrote {}", PathBuf::from(&arguments[1]).display());
    Ok(())
}

fn sample_json(
    frame: usize,
    timing: CompletionTiming,
    stats: matplotlib_gx_core::render::primitives::stroke::LineDrawStats,
) -> serde_json::Value {
    json!({
        "frame": frame,
        "prepare_ns": timing.prepare.as_nanos(),
        "encode_ns": timing.encode.as_nanos(),
        "submit_ns": timing.submit.as_nanos(),
        "wait_ns": timing.wait.as_nanos(),
        "gpu_draw_ns": timing.gpu.map(|gpu| gpu.draw.as_nanos()),
        "gpu_copy_ns": timing.gpu.map(|gpu| gpu.copy.as_nanos()),
        "timestamp_read_ns": timing.timestamp_read.as_nanos(),
        "total_ns": timing.prepare.as_nanos() + timing.encode.as_nanos()
            + timing.submit.as_nanos() + timing.wait.as_nanos(),
        "work": {
            "point_upload_bytes": stats.point_upload_bytes,
            "run_id_upload_bytes": stats.run_id_upload_bytes,
            "data_point_scans": stats.data_point_scans,
            "buffer_creations": stats.buffer_creations,
            "draw_calls": stats.draw_calls,
            "segment_vertex_count": stats.segment_vertex_count,
            "join_vertex_count": stats.join_vertex_count,
            "disc_vertex_count": stats.disc_vertex_count,
            "disc_draw_calls": stats.disc_draw_calls,
            "vertices": stats.segment_vertex_count + stats.join_vertex_count + stats.disc_vertex_count,
        },
    })
}
