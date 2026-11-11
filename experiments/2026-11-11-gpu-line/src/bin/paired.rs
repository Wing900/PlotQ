//! Candidate side of the fixed CPU-readable-output paired benchmark.
use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineStyle, LineUpdate},
    render::{
        Antialiasing, LineRenderRequest, OffscreenRenderer, RenderOptions,
        line::{LineAppearance, LineCap, LineJoin, LineView},
    },
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs,
    hint::black_box,
    io::Write,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

const ENDPOINT_READBACK: &str = "update_and_draw_to_completion";
const ENDPOINT_RENDER_COMPLETION: &str = "update_and_draw_to_render_target_completion";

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
        "round" => Ok(LineCap::Round),
        "square" => Err("square cap is not supported".into()),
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

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if !matches!(arguments.len(), 2 | 3) {
        return Err(
            "usage: paired <input.json> <new-output.json> [render_target_completion]".into(),
        );
    }
    let endpoint = arguments
        .get(2)
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| ENDPOINT_READBACK.to_string());
    if !matches!(
        endpoint.as_str(),
        ENDPOINT_READBACK | ENDPOINT_RENDER_COMPLETION
    ) {
        return Err("unsupported paired endpoint".into());
    }
    let bytes = fs::read(&arguments[0])?;
    let input: Input = serde_json::from_slice(&bytes)?;
    if cfg!(debug_assertions)
        || input.schema_version != 1
        || input.warmup_frames == 0
        || input.measured_frames < 20
        || input.data.len() != 2
        || input.data[0].len() < 2
        || input.data[0].len() != input.data[1].len()
        || !matches!(input.mode.as_str(), "static" | "pan" | "update")
        || input.views.len() != input.warmup_frames + input.measured_frames
    {
        return Err("invalid paired workload or non-release build".into());
    }
    let mut renderer = OffscreenRenderer::new(RenderOptions {
        width: 640,
        height: 480,
        background_srgb8: [255; 4],
        antialiasing: Antialiasing::Msaa4,
    })?;
    let cap = parse_cap(&input.cap)?;
    let join = parse_join(&input.join)?;
    if !input.width_points.is_finite() || input.width_points <= 0.0 {
        return Err("invalid width_points".into());
    }
    let appearance = LineAppearance {
        cap,
        join,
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
    let mut work = Vec::new();
    let mut pixel_readback_bytes = 0_u64;
    let mut readback_calls = 0_u64;
    for (index, ranges) in input.views.iter().enumerate() {
        let started = Instant::now();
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
        renderer.draw_line(LineRenderRequest {
            line: &line,
            view,
            appearance,
        })?;
        if endpoint == ENDPOINT_RENDER_COMPLETION {
            renderer.wait_for_last_draw(Duration::from_secs(10))?;
        } else {
            let image = renderer.readback()?;
            black_box(&image.rgba);
            pixel_readback_bytes = u64::try_from(image.rgba.len())?;
            readback_calls = 1;
        }
        let elapsed = u64::try_from(started.elapsed().as_nanos())?;
        if index >= input.warmup_frames {
            let stats = renderer.last_line_stats().ok_or("missing work counters")?;
            if stats.buffer_creations != 0
                || (input.mode != "update"
                    && (stats.point_upload_bytes != 0
                        || stats.run_id_upload_bytes != 0
                        || stats.data_point_scans != 0))
            {
                return Err("steady-state work gate violated".into());
            }
            if input.mode == "update"
                && (stats.point_upload_bytes == 0 || stats.data_point_scans == 0)
            {
                return Err("update was not processed".into());
            }
            samples.push(elapsed);
            work.push(json!({"point_upload_bytes":stats.point_upload_bytes,
                "run_id_upload_bytes":stats.run_id_upload_bytes, "data_point_scans":stats.data_point_scans,
                "buffer_creations":stats.buffer_creations, "draw_calls":stats.draw_calls,
                "segment_vertex_count":stats.segment_vertex_count,
                "join_vertex_count":stats.join_vertex_count,
                "disc_vertex_count":stats.disc_vertex_count,
                "disc_draw_calls":stats.disc_draw_calls,
                "vertices":stats.segment_vertex_count + stats.join_vertex_count + stats.disc_vertex_count,
                "pixel_readback_bytes":pixel_readback_bytes,
                "readback_calls":readback_calls}));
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
    let output = json!({"schema_version":1, "input_sha256":format!("{:x}", Sha256::digest(&bytes)),
        "endpoint":endpoint, "appearance":{"cap":input.cap,"join":input.join,"width_points":input.width_points},
        "samples_ns":samples, "work":work,
        "pixel_readback_bytes":pixel_readback_bytes, "readback_calls":readback_calls,
        "peak_rss_bytes":peak_rss_bytes,
        "identity":{"adapter":info.adapter,"backend":info.backend,"device_type":info.device_type,
            "driver":info.driver,"format":info.format,"sample_count":info.sample_count,"release":true}});
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(PathBuf::from(&arguments[1]))?;
    file.write_all(&serde_json::to_vec_pretty(&output)?)?;
    Ok(())
}
