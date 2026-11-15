//! Candidate side of the fixed CPU-readable-output paired benchmark.
use matplotlib_gx_core::{
    model::{
        Line2D, LineData, LineId, LineStyle, LineUpdate, Path2D, PathCommand, PathData, PathId,
        PathUpdate,
    },
    render::{
        Antialiasing, LineRenderRequest, OffscreenRenderer, RendererConfig,
        primitives::stroke::{
            CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineCap, LineDash,
            LineJoin, LineView,
        },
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
    #[serde(default)]
    data: Vec<Vec<[f64; 2]>>,
    #[serde(default)]
    paths: Vec<PathSpec>,
    #[serde(default)]
    paths_alt: Vec<PathSpec>,
    views: Vec<[f64; 4]>,
    #[serde(default = "default_cap")]
    cap: String,
    #[serde(default = "default_join")]
    join: String,
    #[serde(default = "default_width_points")]
    width_points: f64,
    #[serde(default)]
    dash: Option<DashSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PathSpec {
    id: u64,
    #[serde(default = "default_color")]
    color: [f32; 4],
    #[serde(default = "default_width_points")]
    width_points: f64,
    #[serde(default = "default_visible")]
    visible: bool,
    #[serde(default = "default_tolerance_px")]
    tolerance_px: f64,
    commands: Vec<CommandSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandSpec {
    code: String,
    points: Vec<[f64; 2]>,
}

fn default_color() -> [f32; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

fn default_visible() -> bool {
    true
}

fn default_tolerance_px() -> f64 {
    0.25
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DashSpec {
    pattern: Vec<f64>,
    offset: f64,
    cap: String,
    join: String,
    miter_limit: f32,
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

fn build_paths(specs: &[PathSpec]) -> Result<Vec<Path2D>, Box<dyn Error>> {
    let mut paths = Vec::with_capacity(specs.len());
    for spec in specs {
        let mut commands = Vec::with_capacity(spec.commands.len());
        for command in &spec.commands {
            let point =
                |index: usize| -> Result<[f64; 2], Box<dyn Error>> {
                    command.points.get(index).copied().ok_or_else(|| {
                        format!("command {} needs point {}", command.code, index).into()
                    })
                };
            commands.push(match command.code.as_str() {
                "move" => {
                    if command.points.len() != 1 {
                        return Err("move needs exactly one point".into());
                    }
                    PathCommand::MoveTo(point(0)?)
                }
                "line" => {
                    if command.points.len() != 1 {
                        return Err("line needs exactly one point".into());
                    }
                    PathCommand::LineTo(point(0)?)
                }
                "quad" => {
                    if command.points.len() != 2 {
                        return Err("quad needs control and end".into());
                    }
                    PathCommand::QuadTo {
                        control: point(0)?,
                        to: point(1)?,
                    }
                }
                "cubic" => {
                    if command.points.len() != 3 {
                        return Err("cubic needs two controls and end".into());
                    }
                    PathCommand::CubicTo {
                        control1: point(0)?,
                        control2: point(1)?,
                        to: point(2)?,
                    }
                }
                "close" => {
                    // CLOSEPOLY carries no vertex; the closing chord runs to
                    // the subpath start.
                    if !command.points.is_empty() {
                        return Err("close carries no point".into());
                    }
                    PathCommand::ClosePath
                }
                other => return Err(format!("unknown path command: {other}").into()),
            });
        }
        let data = PathData::new(commands)?;
        let style = LineStyle {
            color: spec.color,
            width_points: spec.width_points,
            visible: spec.visible,
        };
        paths.push(Path2D::new(PathId::new(spec.id), data, style)?);
    }
    Ok(paths)
}

fn curve_gate(
    input: &Input,
    stats: matplotlib_gx_core::render::primitives::stroke::LineDrawStats,
    paths: usize,
) -> Result<(), Box<dyn Error>> {
    if stats.buffer_creations != 0 || usize::try_from(stats.curve_count)? != paths {
        return Err("curve resident resource invariant violated".into());
    }
    let cached = stats.curve_expansions == 0
        && stats.curve_command_upload_bytes == 0
        && stats.curve_bound_upload_bytes == 0
        && stats.curve_cap_upload_bytes == 0
        && stats.curve_scanned_commands == 0;
    match input.mode.as_str() {
        "static" | "pan" if !cached => Err("static/pan curve path did GPU or CPU work".into()),
        "scale"
            if stats.curve_expansions != 1
                || stats.curve_command_upload_bytes != 0
                || stats.curve_cap_upload_bytes != 0
                || stats.curve_bound_upload_bytes == 0
                || stats.curve_scanned_commands != 0 =>
        {
            Err("scale curve path did not recompute only the expansion".into())
        }
        "update"
            if stats.curve_expansions != 1
                || stats.curve_command_upload_bytes == 0
                || stats.curve_scanned_commands == 0 =>
        {
            Err("curve update did not re-encode and re-expand".into())
        }
        _ => Ok(()),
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
    let curves = !input.paths.is_empty();
    if cfg!(debug_assertions)
        || input.schema_version != 1
        || input.warmup_frames == 0
        || input.measured_frames < 20
        || !matches!(input.mode.as_str(), "static" | "pan" | "scale" | "update")
        || input.views.len() != input.warmup_frames + input.measured_frames
    {
        return Err("invalid paired workload or non-release build".into());
    }
    if curves {
        if input.paths.len() > 64
            || input.dash.is_some()
            || (input.mode == "update" && input.paths_alt.len() != input.paths.len())
        {
            return Err("invalid curve workload".into());
        }
    } else if input.data.len() != 2
        || input.data[0].len() < 2
        || input.data[0].len() != input.data[1].len()
    {
        return Err("invalid paired workload or non-release build".into());
    }
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 480,
        background_srgb8: [255; 4],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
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
    let dash = match input.dash.as_ref() {
        Some(spec) => Some(LineDash::new(
            &spec.pattern,
            spec.offset,
            parse_cap(&spec.cap)?,
            parse_join(&spec.join)?,
            spec.miter_limit,
        )?),
        None => None,
    };
    appearance.validate()?;
    let mut samples = Vec::new();
    let mut work = Vec::new();
    let mut pixel_readback_bytes = 0_u64;
    let mut readback_calls = 0_u64;
    if curves {
        let mut paths = build_paths(&input.paths)?;
        let alt = build_paths(&input.paths_alt)?;
        for (index, ranges) in input.views.iter().enumerate() {
            let started = Instant::now();
            if input.mode == "update" {
                for (path, target) in paths.iter_mut().zip(alt.iter()) {
                    path.commit(
                        PathUpdate::new(path.revisions().commit).with_data(target.data().clone()),
                    )?;
                }
            }
            let view = LineView::from_ranges(
                [ranges[0], ranges[1]],
                [ranges[2], ranges[3]],
                [640.0, 480.0],
                100.0,
            )?;
            let requests: Vec<_> = input
                .paths
                .iter()
                .zip(paths.iter())
                .map(|(spec, path)| {
                    Ok(CurveRenderRequest {
                        path,
                        view,
                        appearance,
                        tolerance: CurveTolerance::new(spec.tolerance_px)?,
                        limits: CurveLimits::default(),
                        dash: None,
                    })
                })
                .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
            renderer.draw_frame_with_paths(&[], &requests)?;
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
                curve_gate(&input, stats, paths.len())?;
                samples.push(elapsed);
                work.push(json!({
                    "curve_count":stats.curve_count,
                    "curve_command_count":stats.curve_command_count,
                    "curve_point_capacity":stats.curve_point_capacity,
                    "curve_run_count":stats.curve_run_count,
                    "curve_command_upload_bytes":stats.curve_command_upload_bytes,
                    "curve_bound_upload_bytes":stats.curve_bound_upload_bytes,
                    "curve_cap_upload_bytes":stats.curve_cap_upload_bytes,
                    "curve_expansions":stats.curve_expansions,
                    "curve_scanned_commands":stats.curve_scanned_commands,
                    "buffer_creations":stats.buffer_creations,
                    "draw_calls":stats.draw_calls,
                    "pixel_readback_bytes":pixel_readback_bytes,
                    "readback_calls":readback_calls
                }));
            }
        }
    } else {
        let mut line = Line2D::new(
            LineId::new(1),
            LineData::from_points(input.data[0].clone()),
            LineStyle {
                color: [0.0, 0.0, 0.0, 1.0],
                width_points: input.width_points,
                visible: true,
            },
        )?;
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
                dash,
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
                    "dash_line_count":stats.dash_line_count,
                    "dash_vertex_bound":stats.dash_vertex_bound,
                    "dash_upload_bytes":stats.dash_upload_bytes,
                    "dash_scan_points":stats.dash_scan_points,
                    "dash_tessellations":stats.dash_tessellations,
                    "vertices":stats.segment_vertex_count + stats.join_vertex_count + stats.disc_vertex_count,
                    "pixel_readback_bytes":pixel_readback_bytes,
                    "readback_calls":readback_calls}));
            }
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
        "endpoint":endpoint, "curves":curves, "path_count":input.paths.len(),
        "appearance":{"cap":input.cap,"join":input.join,"width_points":input.width_points,
            "tolerance_px":input.paths.first().map(|spec| spec.tolerance_px),
            "dash":input.dash.as_ref().map(|spec| json!({"pattern":spec.pattern,"offset":spec.offset,"cap":spec.cap,"join":spec.join,"miter_limit":spec.miter_limit}))},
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
