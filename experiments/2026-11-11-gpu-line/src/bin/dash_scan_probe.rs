//! Diagnostic scan-granularity probe for dashed lines.
//!
//! Compares one long dash run against many shorter finite runs with the same
//! total point count and one indirect draw. Both variants execute the same dash
//! shader; the many-run case exposes more phase-scan workgroups in parallel.
//! This probe is diagnostic only and is not an official paired benchmark or
//! acceptance endpoint.

use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::primitives::stroke::{
    LineAppearance, LineCap, LineDash, LineJoin, LineRenderRequest, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use serde_json::json;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 6 {
        return Err(
            "usage: dash-scan-probe <points_per_run> <run_count> <static|update> <warmup> <frames> <out.json>"
                .into(),
        );
    }
    let points: usize = args[0].to_string_lossy().parse()?;
    let runs: usize = args[1].to_string_lossy().parse()?;
    let mode = args[2].to_string_lossy();
    let warmup: usize = args[3].to_string_lossy().parse()?;
    let frames: usize = args[4].to_string_lossy().parse()?;
    let output = PathBuf::from(args[5].to_string_lossy().as_ref());
    if points < 2
        || runs == 0
        || warmup == 0
        || frames < 20
        || !matches!(mode.as_ref(), "static" | "update")
    {
        return Err("invalid probe arguments".into());
    }
    let total_points = points.checked_mul(runs).ok_or("point count overflow")?;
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
    let dash = LineDash::new(&[6.0, 3.0], 0.0, LineCap::Butt, LineJoin::Miter, 4.0)?;
    let appearance = LineAppearance {
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        miter_limit: 4.0,
    };
    let mut line = Line2D::new(
        LineId::new(1),
        LineData::from_points(segmented_polyline(points, runs, 0.0)),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 2.0,
            visible: true,
        },
    )?;
    let view = LineView::from_ranges([0.0, 100.0], [0.0, 100.0], [640.0, 480.0], 100.0)?;
    let mut samples = Vec::new();
    for frame in 0..warmup + frames {
        if mode.as_ref() == "update" {
            line.commit(LineUpdate::new(line.revisions().commit).with_data(
                LineData::from_points(segmented_polyline(points, runs, frame as f64 * 0.01)),
            ))?;
        }
        let timing = renderer.draw_completion_stamped(&[LineRenderRequest {
            line: &line,
            view,
            appearance,
            dash: Some(dash),
        }])?;
        if frame < warmup {
            continue;
        }
        samples.push(json!({
            "frame": frame,
            "prepare_ns": timing.prepare.as_nanos(),
            "submit_ns": timing.submit.as_nanos(),
            "wait_ns": timing.wait.as_nanos(),
            "gpu_draw_ns": timing.gpu.map(|gpu| gpu.draw.as_nanos()),
            "total_ns": timing.prepare.as_nanos() + timing.submit.as_nanos()
                + timing.wait.as_nanos(),
        }));
    }
    let info = renderer.info();
    let output_json = json!({
        "schema_version": 1,
        "probe": "dash scan granularity; one line, long run vs many short runs",
        "points_per_run": points,
        "run_count": runs,
        "total_points": total_points,
        "mode": mode,
        "warmup_frames": warmup,
        "measured_frames": frames,
        "dash": {"pattern": [6.0, 3.0], "offset": 0.0, "cap": "butt", "join": "miter"},
        "identity": {
            "adapter": info.adapter, "backend": info.backend,
            "device_type": info.device_type, "driver": info.driver,
            "format": info.format, "sample_count": info.sample_count,
        },
        "samples": samples,
    });
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)?;
    file.write_all(&serde_json::to_vec_pretty(&output_json)?)?;
    println!("wrote {}", output.display());
    Ok(())
}

fn segmented_polyline(points: usize, runs: usize, phase: f64) -> Vec<[f64; 2]> {
    let mut values = Vec::with_capacity(points * runs + runs.saturating_sub(1));
    for run in 0..runs {
        if run > 0 {
            values.push([f64::NAN, f64::NAN]);
        }
        for index in 0..points {
            let x = (index as f64 * 0.01 + phase + run as f64 * 0.25).rem_euclid(100.0);
            let y = 50.0 + 30.0 * (index as f64 * 0.37).sin();
            values.push([x, y]);
        }
    }
    values
}
