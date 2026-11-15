//! Offscreen GPU line performance probe.
//!
//! Runs one workload serially: static redraw, view pan/zoom, or full data
//! update. Every frame uses the stamped draw + explicit readback path, so GPU
//! draw timestamps and readback phases are separate. The binary enforces the
//! zero-scan/zero-point-upload/zero-buffer-creation gates for static and
//! pan/zoom frames.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::hint::black_box;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, LineCap, LineJoin, LineView};
use matplotlib_gx_core::render::{
    Antialiasing, LineRenderRequest, OffscreenRenderer, RendererConfig,
};
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Workload {
    Static,
    Pan,
    Update,
}

impl Workload {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "static" => Ok(Self::Static),
            "pan" => Ok(Self::Pan),
            "update" => Ok(Self::Update),
            other => Err(format!("unknown workload: {other}").into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::Pan => "pan",
            Self::Update => "update",
        }
    }
}

fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let workload = Workload::parse(
        arguments
            .next()
            .ok_or(
                "usage: gx-line-perf <static|pan|update> <points> <warmup> <frames> <output.json>",
            )?
            .to_str()
            .ok_or("invalid workload")?,
    )?;
    let points: usize = arguments
        .next()
        .ok_or("missing point count")?
        .to_str()
        .ok_or("invalid point count")?
        .parse()?;
    let warmup: usize = arguments
        .next()
        .ok_or("missing warmup count")?
        .to_str()
        .ok_or("invalid warmup")?
        .parse()?;
    let measured: usize = arguments
        .next()
        .ok_or("missing measured count")?
        .to_str()
        .ok_or("invalid measured count")?
        .parse()?;
    let output = PathBuf::from(arguments.next().ok_or("missing output path")?);
    let cap = match arguments.next() {
        Some(value) => parse_cap(&value.to_string_lossy())?,
        None => LineCap::Butt,
    };
    let join = match arguments.next() {
        Some(value) => parse_join(&value.to_string_lossy())?,
        None => LineJoin::Miter,
    };
    let width_points = match arguments.next() {
        Some(value) => value.to_str().ok_or("invalid width")?.parse::<f64>()?,
        None => 2.0,
    };
    if arguments.next().is_some() {
        return Err("unexpected extra arguments".into());
    }
    if points < 2 || warmup == 0 || measured < 20 {
        return Err("require points>=2, warmup>=1, measured>=20".into());
    }
    if !width_points.is_finite() || width_points <= 0.0 {
        return Err("require finite positive width_points".into());
    }
    let appearance = LineAppearance {
        cap,
        join,
        miter_limit: 4.0,
    };
    appearance.validate()?;
    if output.exists() {
        return Err(format!("output already exists: {}", output.display()).into());
    }

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 480,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let mut line = Line2D::new(
        LineId::new(1),
        LineData::from_points(polyline(points, 0.0)),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points,
            visible: true,
        },
    )?;
    let mut samples = Vec::with_capacity(measured);
    let mut stages = Vec::with_capacity(measured);
    let mut gate_failures = Vec::new();
    let mut total_started = Instant::now();

    for frame in 0..warmup + measured {
        let started = Instant::now();
        if workload == Workload::Update {
            line.commit(
                LineUpdate::new(line.revisions().commit)
                    .with_data(LineData::from_points(polyline(points, frame as f64 * 0.01))),
            )?;
        }
        let view = view_for(workload, frame)?;
        let request = LineRenderRequest {
            line: &line,
            view,
            appearance,
            dash: None,
        };
        let (image, timing) = renderer.draw_readback_split_stamped(request)?;
        black_box(&image.rgba);
        let stats = renderer
            .last_line_stats()
            .ok_or("line stats missing after draw")?;
        let total_ns = started.elapsed().as_nanos();
        if frame >= warmup {
            let expected_points = u32::try_from(points)?;
            let expected_segment = u64::try_from(points)?.saturating_mul(6);
            let round = cap == LineCap::Round || join == LineJoin::Round;
            let expected_join = if join == LineJoin::Round {
                0
            } else {
                expected_segment
            };
            let expected_draws = if cap == LineCap::Round && join == LineJoin::Round {
                if points == 2 { 3 } else { 4 }
            } else if join == LineJoin::Round {
                if points == 2 { 1 } else { 2 }
            } else if cap == LineCap::Round {
                4
            } else {
                2
            };
            let disc_expected = round && (cap == LineCap::Round || points >= 3);
            if stats.point_count != expected_points
                || stats.segment_vertex_count != expected_segment
                || stats.join_vertex_count != expected_join
                || stats.draw_calls != expected_draws
                || (disc_expected && stats.disc_vertex_count == 0)
                || (disc_expected && stats.disc_draw_calls == 0)
                || (!disc_expected && stats.disc_vertex_count != 0)
                || stats.buffer_creations != 0
                || stats.data_point_scans != 0 && workload != Workload::Update
            {
                gate_failures.push(format!(
                    "frame {frame}: stats mismatch point_count={} segment={} join={} disc={} disc_draws={} draws={} scans={}",
                    stats.point_count,
                    stats.segment_vertex_count,
                    stats.join_vertex_count,
                    stats.disc_vertex_count,
                    stats.disc_draw_calls,
                    stats.draw_calls,
                    stats.data_point_scans
                ));
            }
            if workload != Workload::Update
                && (stats.point_upload_bytes != 0
                    || stats.run_id_upload_bytes != 0
                    || stats.buffer_creations != 0
                    || stats.data_point_scans != 0)
            {
                gate_failures.push(format!(
                    "frame {frame}: nonzero steady work point_upload={} run_upload={} buffers={} scans={}",
                    stats.point_upload_bytes,
                    stats.run_id_upload_bytes,
                    stats.buffer_creations,
                    stats.data_point_scans
                ));
            }
            if workload == Workload::Update
                && (stats.point_upload_bytes == 0
                    || stats.run_id_upload_bytes == 0
                    || stats.data_point_scans == 0)
            {
                gate_failures.push(format!(
                    "frame {frame}: update did not upload/scan point_upload={} run_upload={} scans={}",
                    stats.point_upload_bytes,
                    stats.run_id_upload_bytes,
                    stats.data_point_scans
                ));
            }
            samples.push(u64::try_from(total_ns)?);
            stages.push(serde_json::json!({
                "frame": frame,
                "total_ns": total_ns,
                "draw_submit_ns": timing.draw_submit.as_nanos(),
                "draw_wait_ns": timing.draw_wait.as_nanos(),
                "readback_prepare_ns": timing.readback.prepare.as_nanos(),
                "readback_wait_ns": timing.readback.wait.as_nanos(),
                "readback_copy_ns": timing.readback.copy.as_nanos(),
                "timestamp_read_ns": timing.timestamp_read.as_nanos(),
                "gpu_draw_ns": timing.gpu.map(|gpu| gpu.draw.as_nanos()),
                "gpu_copy_ns": timing.gpu.map(|gpu| gpu.copy.as_nanos()),
                "stats": stats_json(stats),
            }));
        }
        if frame == 0 {
            total_started = Instant::now();
        }
    }

    let info = renderer.info();
    let draw_calls_per_frame = stages
        .last()
        .and_then(|stage| stage["stats"]["draw_calls"].as_u64())
        .unwrap_or(0);
    let report = serde_json::json!({
        "schema_version": 1,
        "status": if gate_failures.is_empty() { "MEASURED_NOT_EVALUATED" } else { "FAIL" },
        "workload": workload.name(),
        "appearance": {"cap": cap_name(cap), "join": join_name(join), "width_points": width_points},
        "points": points,
        "warmup_frames": warmup,
        "measured_frames": measured,
        "rounds": 1,
        "submit_protocol": {
            "draw_submits_per_frame": 1,
            "readback_copy_submits_per_frame": 1,
            "timestamp_resolve_submits_per_frame": 1,
            "total_submits_per_frame": 3,
            "note": "offscreen stamped readback path; window display path uses one draw submit plus present and no readback"
        },
        "draw_calls_per_frame": draw_calls_per_frame,
        "timed_operations": [
            "data update (update workload only)",
            "line prepare/encode/submit",
            "stamped render pass",
            "wait for draw submission",
            "explicit texture copy + map readback"
        ],
        "excluded": [
            "process startup",
            "renderer creation",
            "input construction outside update workload"
        ],
        "gate_failures": gate_failures,
        "samples_ns": samples,
        "stage_samples": stages,
        "elapsed_ns": total_started.elapsed().as_nanos(),
        "identity": {
            "adapter": info.adapter,
            "backend": info.backend,
            "device_type": info.device_type,
            "driver": info.driver,
            "format": info.format,
            "sample_count": info.sample_count,
            "antialiasing": info.antialiasing,
            "release": !cfg!(debug_assertions),
        },
        "environment": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "processor_identifier": std::env::var("PROCESSOR_IDENTIFIER").ok(),
            "peak_rss_bytes": peak_rss(),
        },
        "source_identity": source_identity()?,
        "notes": [
            "submit return is not GPU completion",
            "GPU draw timestamp is the render-pass timestamp range, not display latency",
            "offscreen path performs explicit readback; display path does not",
            "no performance threshold is frozen"
        ]
    });
    let path = output;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(&serde_json::to_vec_pretty(&report)?)?;
    println!("wrote {}", path.display());
    if !gate_failures.is_empty() {
        return Err(format!("{} performance gates failed", gate_failures.len()).into());
    }
    Ok(())
}

fn polyline(points: usize, phase: f64) -> Vec<[f64; 2]> {
    (0..points)
        .map(|index| {
            let t = index as f64 / (points - 1) as f64;
            let x = 0.05 + 0.9 * t;
            let y = 0.5 + 0.32 * (t * 12.0 + phase).sin();
            [x, y]
        })
        .collect()
}

fn view_for(workload: Workload, frame: usize) -> Result<LineView> {
    let (x0, x1, y0, y1) = match workload {
        Workload::Static | Workload::Update => (0.0, 1.0, 0.0, 1.0),
        Workload::Pan => {
            let phase = frame as f64 * 0.04;
            let zoom = 1.0 + 0.15 * phase.sin().abs();
            let width = 1.0 / zoom;
            let center = 0.5 + 0.08 * phase.sin();
            (center - width * 0.5, center + width * 0.5, 0.0, 1.0)
        }
    };
    Ok(LineView::from_ranges(
        [x0, x1],
        [y0, y1],
        [640.0, 480.0],
        100.0,
    )?)
}

fn stats_json(stats: matplotlib_gx_core::render::primitives::stroke::LineDrawStats) -> serde_json::Value {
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

fn parse_cap(value: &str) -> Result<LineCap> {
    match value {
        "butt" => Ok(LineCap::Butt),
        "square" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(format!("unknown cap: {other}").into()),
    }
}

fn parse_join(value: &str) -> Result<LineJoin> {
    match value {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(format!("unknown join: {other}").into()),
    }
}

fn cap_name(cap: LineCap) -> &'static str {
    match cap {
        LineCap::Butt => "butt",
        LineCap::Square => "square",
        LineCap::Round => "round",
    }
}

fn join_name(join: LineJoin) -> &'static str {
    match join {
        LineJoin::Miter => "miter",
        LineJoin::Bevel => "bevel",
        LineJoin::Round => "round",
    }
}

fn peak_rss() -> Option<u64> {
    let query = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}

fn source_identity() -> Result<serde_json::Value> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("workspace root unavailable")?;
    let files = [
        "src-core/gx-engine/src/render/line/mod.rs",
        "src-core/gx-engine/src/render/line/prepare.rs",
        "src-core/gx-engine/src/render/line/resources.rs",
        "src-core/gx-engine/src/render/line/pipeline.rs",
        "src-core/gx-engine/src/render/line/line.wgsl",
        "Cargo.lock",
    ];
    let mut hashes = Vec::new();
    for relative in files {
        let path = root.join(relative);
        let bytes = fs::read(&path)?;
        hashes.push(serde_json::json!({
            "path": relative,
            "sha256": format!("{:x}", Sha256::digest(&bytes)),
        }));
    }
    Ok(serde_json::json!({
        "manifest_dir": env!("CARGO_MANIFEST_DIR"),
        "files": hashes,
    }))
}
