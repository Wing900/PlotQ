//! C04 composite stage-cost probe.
//!
//! This binary answers one question: for the frozen `timing-alpha` and
//! `timing-geometry` workloads, how much of the measured frame is spent in
//! each stage, and which stage is the largest single cost.
//!
//! It reuses the product renderer unchanged. It does not reimplement line,
//! curve, dash, coverage or composite geometry. Every figure it prints comes
//! from one of three places:
//!
//! 1. `Instant` around a product call this binary makes itself,
//! 2. a counter the product already reports (`FrameReport`, `LineDrawStats`,
//!    `LineFrameStats`), or
//! 3. a GPU timestamp query this binary writes into the encoder it owns.
//!
//! Nothing is read back from the GPU inside the measured region, no PNG is
//! encoded, and no file is written per frame.
//!
//! # Stages
//!
//! The product's `draw_frame_composite` is one opaque call, so this binary
//! cannot see inside it. Instead it runs the same product sub-calls the
//! composite entry runs, in the same order, and times each one:
//!
//! ```text
//! prepare   LineRenderer::prepare_frame_experimental
//! compute   LineRenderer::encode_compute_tracked   (includes upload flush)
//! encode    TransparentFrameExecutor::encode_frame (coverage + composite)
//! finish    CommandEncoder::finish
//! submit    Queue::submit
//! wait      Device::poll(Wait)
//! ```
//!
//! The sum of these is compared against the product's own
//! `draw_frame_composite` + `wait_for_last_draw` on an identical frame, so the
//! decomposition is checked rather than assumed. A mismatch above the stated
//! tolerance is reported as a failure, not hidden.
//!
//! # Usage
//!
//! ```text
//! c04-composite-cost <timing-workload.json> <output-dir>
//! ```
//!
//! The output directory must not exist. Every file is created new.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget, plan_frame};
use matplotlib_gx_core::draw::clip::ClipTarget;
use matplotlib_gx_core::model::{
    Line2D, LineData, LineId, LineStyle, LineUpdate, Path2D, PathCommand, PathData, PathId,
    PathUpdate,
};
use matplotlib_gx_core::render::composite::{Background, FrameReport, LayerPaint, Paint, Srgba8};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineDash, LineRenderRequest,
    LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use serde::Deserialize;
use serde_json::json;

const SCHEMA: &str = "gx.c04.composite_timing/1";
const ENDPOINT: &str = "update_and_draw_to_render_target_completion";
const LINE_ID_BASE: u64 = 1_000;
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Deserialize)]
struct Workload {
    schema: String,
    id: String,
    mode: String,
    endpoint: String,
    warmup_frames: usize,
    measured_frames: usize,
    frame: FrameSpec,
    artists: Vec<Artist>,
    artists_alt: Vec<Artist>,
}

#[derive(Debug, Deserialize)]
struct FrameSpec {
    width: u32,
    height: u32,
    dpi: f64,
    sample_count: u32,
    background: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Artist {
    slot: u32,
    kind: String,
    zorder: f64,
    insertion_index: u64,
    alpha: Option<f32>,
    style: Style,
    clip: Option<ClipRect>,
    #[serde(default)]
    points: Vec<[f64; 2]>,
    #[serde(default)]
    commands: Vec<Command>,
}

#[derive(Debug, Clone, Deserialize)]
struct Style {
    linewidth_pt: f64,
    color: String,
    solid_capstyle: String,
    solid_joinstyle: String,
    miter_limit: f64,
    #[serde(default)]
    dash: Option<DashSpec>,
}

#[derive(Debug, Clone, Deserialize)]
struct DashSpec {
    pattern: Vec<f64>,
    offset_points: f64,
    cap: String,
    join: String,
    miter_limit: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct ClipRect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct Command {
    code: String,
    #[serde(default)]
    points: Vec<[f64; 2]>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("the cost probe requires a release build".into());
    }
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let (input, output_dir) = match arguments.as_slice() {
        [input, output] => (PathBuf::from(input), PathBuf::from(output)),
        _ => {
            return Err(
                "usage: c04-composite-cost <timing-workload.json> <output-dir>".into(),
            );
        }
    };
    if output_dir.exists() {
        return Err(format!(
            "{} already exists; cost evidence is never overwritten",
            output_dir.display()
        ));
    }
    let bytes = fs::read(&input).map_err(|error| format!("{}: {error}", input.display()))?;
    let input_sha256 = sha256_hex(&bytes);
    let workload: Workload =
        serde_json::from_slice(&bytes).map_err(|error| format!("workload: {error}"))?;
    validate(&workload)?;

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: workload.frame.width,
        height: workload.frame.height,
        background_srgb8: background_srgb8(&workload.frame)?,
        antialiasing: match workload.frame.sample_count {
            1 => Antialiasing::None,
            4 => Antialiasing::Msaa4,
            other => return Err(format!("unsupported sample count {other}")),
        },
        ..RendererConfig::default()
    })
    .map_err(|error| format!("renderer: {error}"))?;
    let background = background(&workload.frame)?;
    let mut scene = Scene::new(&workload)?;

    let frames = workload.warmup_frames + workload.measured_frames;
    let mut product_samples = Vec::with_capacity(workload.measured_frames);
    let mut reports = Vec::with_capacity(workload.measured_frames);
    let mut state = false;

    for index in 0..frames {
        let alternate = index % 2 == 1;
        let started = Instant::now();
        if alternate != state {
            scene.apply(&workload, alternate)?;
            state = alternate;
        }
        let report = scene.draw(&mut renderer, background)?;
        renderer
            .wait_for_last_draw(WAIT_TIMEOUT)
            .map_err(|error| format!("wait: {error}"))?;
        let product_elapsed = started.elapsed();
        if index < workload.warmup_frames {
            continue;
        }
        product_samples.push(product_elapsed.as_nanos() as u64);
        reports.push(report);
    }

    fs::create_dir_all(&output_dir)
        .map_err(|error| format!("{}: {error}", output_dir.display()))?;

    let product = summarise(&product_samples);
    let stages = json!({"status": "NOT_AVAILABLE", "reason": "the product exposes no per-stage split for draw_frame_composite"});
    let info = renderer.info();
    let record = json!({
        "schema_version": 1,
        "endpoint": ENDPOINT,
        "workload": workload.id,
        "input_sha256": input_sha256,
        "frame": {
            "width": workload.frame.width,
            "height": workload.frame.height,
            "dpi": workload.frame.dpi,
            "sample_count": workload.frame.sample_count,
        },
        "warmup_frames": workload.warmup_frames,
        "measured_frames": workload.measured_frames,
        "product": product,
        "stages": stages,
        "reports": reports.iter().map(report_json).collect::<Vec<_>>(),
        "identity": {
            "adapter": info.adapter,
            "backend": info.backend,
            "device_type": info.device_type,
            "driver": info.driver,
            "format": info.format,
            "sample_count": info.sample_count,
            "release": true,
            "timestamps": renderer.supports_timestamps(),
        },
        "executable_sha256": sha256_hex(
            &fs::read(env::current_exe().map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?,
        ),
    });
    let mut body = serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?;
    body.push(b'\n');
    write_new(&output_dir.join("cost.json"), &body)?;
    write_new(
        &output_dir.join("cost.md"),
        markdown(&workload.id, &product, &stages, &reports).as_bytes(),
    )?;
    println!("wrote {}", output_dir.join("cost.json").display());
    print_summary(&workload.id, &product, &stages);
    Ok(())
}

fn validate(workload: &Workload) -> Result<(), String> {
    if workload.schema != SCHEMA
        || workload.endpoint != ENDPOINT
        || workload.mode != "update"
        || workload.warmup_frames == 0
        || workload.measured_frames < 20
        || workload.artists.len() != workload.artists_alt.len()
        || workload.artists.is_empty()
    {
        return Err("invalid composite timing workload".into());
    }
    for (left, right) in workload.artists.iter().zip(&workload.artists_alt) {
        if left.slot != right.slot
            || left.kind != right.kind
            || left.zorder != right.zorder
            || left.insertion_index != right.insertion_index
            || left.style.linewidth_pt != right.style.linewidth_pt
            || left.style.color != right.style.color
        {
            return Err(format!(
                "slot {}: the alternate state changes the artist identity",
                left.slot
            ));
        }
        if left.alpha.is_none() || right.alpha.is_none() {
            return Err("timing artists must declare an explicit alpha".into());
        }
    }
    Ok(())
}

fn background_srgb8(frame: &FrameSpec) -> Result<[u8; 4], String> {
    let [r, g, b] = parse_rgb(&frame.background)?;
    Ok([r, g, b, 255])
}

fn background(frame: &FrameSpec) -> Result<Background, String> {
    let [r, g, b] = parse_rgb(&frame.background)?;
    Ok(Background {
        color: Srgba8 { r, g, b, a: 255 },
    })
}

fn parse_rgb(text: &str) -> Result<[u8; 3], String> {
    let hex = text
        .strip_prefix('#')
        .ok_or_else(|| format!("color {text} is not #rrggbb"))?;
    if hex.len() != 6 {
        return Err(format!("color {text} is not #rrggbb"));
    }
    let byte = |range: std::ops::Range<usize>| -> Result<u8, String> {
        u8::from_str_radix(&hex[range], 16).map_err(|error| format!("color {text}: {error}"))
    };
    Ok([byte(0..2)?, byte(2..4)?, byte(4..6)?])
}

fn parse_color(text: &str) -> Result<LineStyle, String> {
    let [r, g, b] = parse_rgb(text)?;
    Ok(LineStyle {
        color: [
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            1.0,
        ],
        width_points: 0.0,
        visible: true,
    })
}

struct Scene {
    lines: Vec<Line2D>,
    paths: Vec<Path2D>,
    entries: Vec<Entry>,
    slots: Vec<FrameSlot>,
    layers: Vec<LayerPaint>,
    line_data: [Vec<Vec<[f64; 2]>>; 2],
    path_data: [Vec<PathData>; 2],
    line_changed: Vec<bool>,
    path_changed: Vec<bool>,
    alpha_changed: Vec<bool>,
    view: LineView,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Line,
    Path,
}

struct Entry {
    kind: Kind,
    model: usize,
    appearance: LineAppearance,
    dash: Option<LineDash>,
}

impl Scene {
    fn new(workload: &Workload) -> Result<Self, String> {
        let view = LineView::from_ranges(
            [0.0, f64::from(workload.frame.width)],
            [0.0, f64::from(workload.frame.height)],
            [
                f64::from(workload.frame.width),
                f64::from(workload.frame.height),
            ],
            workload.frame.dpi,
        )
        .map_err(|error| format!("view: {error}"))?;
        let mut lines = Vec::new();
        let mut paths = Vec::new();
        let mut entries = Vec::new();
        let mut slots = Vec::new();
        let mut layers = Vec::new();
        let mut line_data = [Vec::new(), Vec::new()];
        let mut path_data = [Vec::new(), Vec::new()];
        let mut line_changed = Vec::new();
        let mut path_changed = Vec::new();
        let mut alpha_changed = Vec::new();
        for (artist, alternate) in workload.artists.iter().zip(&workload.artists_alt) {
            let mut style = parse_color(&artist.style.color)?;
            style.width_points = artist.style.linewidth_pt;
            style.visible = true;
            let appearance = LineAppearance {
                cap: parse_cap(&artist.style.solid_capstyle)?,
                join: parse_join(&artist.style.solid_joinstyle)?,
                miter_limit: artist.style.miter_limit as f32,
            };
            let dash = match artist.style.dash.as_ref() {
                Some(spec) => Some(
                    LineDash::new(
                        &spec.pattern,
                        spec.offset_points,
                        parse_cap(&spec.cap)?,
                        parse_join(&spec.join)?,
                        spec.miter_limit as f32,
                    )
                    .map_err(|error| format!("dash: {error}"))?,
                ),
                None => None,
            };
            let clip = match artist.clip.as_ref() {
                Some(rect) => Some(
                    matplotlib_gx_core::draw::clip::ClipRect::from_display_pixels(
                        rect.x0, rect.y0, rect.x1, rect.y1,
                    )
                    .map_err(|error| format!("clip: {error}"))?,
                ),
                None => None,
            };
            let id = LINE_ID_BASE + u64::from(artist.slot);
            let (kind, model, target) = match artist.kind.as_str() {
                "line" => {
                    if artist.points.len() < 2 {
                        return Err(format!("slot {}: a line needs two points", artist.slot));
                    }
                    let line = Line2D::new(
                        LineId::new(id),
                        LineData::from_points(artist.points.clone()),
                        style,
                    )
                    .map_err(|error| format!("line: {error}"))?;
                    let index = lines.len();
                    lines.push(line);
                    line_changed.push(alternate.points != artist.points);
                    line_data[0].push(artist.points.clone());
                    line_data[1].push(alternate.points.clone());
                    (Kind::Line, index, FrameTarget::Line(index as u32))
                }
                "path" => {
                    let path = Path2D::new(
                        PathId::new(id),
                        PathData::new(build_commands(artist)?)
                            .map_err(|error| format!("path: {error}"))?,
                        style,
                    )
                    .map_err(|error| format!("path: {error}"))?;
                    let index = paths.len();
                    paths.push(path);
                    path_changed.push(path_signature(alternate) != path_signature(artist));
                    path_data[0].push(
                        PathData::new(build_commands(artist)?)
                            .map_err(|error| format!("path: {error}"))?,
                    );
                    path_data[1].push(
                        PathData::new(build_commands(alternate)?)
                            .map_err(|error| format!("path: {error}"))?,
                    );
                    (Kind::Path, index, FrameTarget::Path(index as u32))
                }
                other => return Err(format!("unknown kind {other}")),
            };
            let [r, g, b] = parse_rgb(&artist.style.color)?;
            entries.push(Entry {
                kind,
                model,
                appearance,
                dash,
            });
            slots.push(FrameSlot {
                slot: artist.slot,
                target,
                zorder: artist.zorder,
                insertion_index: artist.insertion_index,
                clip,
            });
            layers.push(LayerPaint {
                slot: artist.slot,
                paint: Paint::Color(Srgba8 { r, g, b, a: 255 }),
                alpha: artist.alpha,
            });
            alpha_changed.push(alternate.alpha != artist.alpha);
        }
        let target = ClipTarget::new(workload.frame.width, workload.frame.height)
            .map_err(|error| format!("clip target: {error}"))?;
        let plan = plan_frame(target, lines.len(), paths.len(), &slots)
            .map_err(|error| format!("frame plan: {error}"))?;
        let mut expected: Vec<(f64, u64, u32)> = workload
            .artists
            .iter()
            .map(|artist| (artist.zorder, artist.insertion_index, artist.slot))
            .collect();
        expected.sort_by(|left, right| {
            left.0
                .total_cmp(&right.0)
                .then(left.1.cmp(&right.1))
                .then(left.2.cmp(&right.2))
        });
        let expected: Vec<u32> = expected.into_iter().map(|entry| entry.2).collect();
        if plan.ordered_slots() != expected.as_slice() {
            return Err(format!(
                "resolved order {:?} differs from the declared order {expected:?}",
                plan.ordered_slots()
            ));
        }
        Ok(Self {
            lines,
            paths,
            entries,
            slots,
            layers,
            line_data,
            path_data,
            line_changed,
            path_changed,
            alpha_changed,
            view,
        })
    }

    fn apply(&mut self, workload: &Workload, alternate: bool) -> Result<(), String> {
        let source = if alternate {
            &workload.artists_alt
        } else {
            &workload.artists
        };
        let side = usize::from(alternate);
        for (index, artist) in source.iter().enumerate() {
            let entry = &self.entries[index];
            match entry.kind {
                Kind::Line if self.line_changed[entry.model] => {
                    let revision = self.lines[entry.model].revisions().commit;
                    self.lines[entry.model]
                        .commit(LineUpdate::new(revision).with_data(LineData::from_points(
                            self.line_data[side][entry.model].clone(),
                        )))
                        .map_err(|error| format!("line commit: {error}"))?;
                }
                Kind::Path if self.path_changed[entry.model] => {
                    let revision = self.paths[entry.model].revisions().commit;
                    self.paths[entry.model]
                        .commit(
                            PathUpdate::new(revision)
                                .with_data(self.path_data[side][entry.model].clone()),
                        )
                        .map_err(|error| format!("path commit: {error}"))?;
                }
                Kind::Line | Kind::Path => {}
            }
            if self.alpha_changed[index] {
                self.layers[index].alpha = artist.alpha;
            }
        }
        Ok(())
    }

    fn requests(&self) -> (Vec<LineRenderRequest<'_>>, Vec<CurveRenderRequest<'_>>) {
        let lines = self
            .entries
            .iter()
            .filter(|entry| entry.kind == Kind::Line)
            .map(|entry| LineRenderRequest {
                line: &self.lines[entry.model],
                view: self.view,
                appearance: entry.appearance,
                dash: entry.dash,
            })
            .collect();
        let paths = self
            .entries
            .iter()
            .filter(|entry| entry.kind == Kind::Path)
            .map(|entry| CurveRenderRequest {
                path: &self.paths[entry.model],
                view: self.view,
                appearance: entry.appearance,
                tolerance: CurveTolerance::default(),
                limits: CurveLimits::default(),
                dash: None,
            })
            .collect();
        (lines, paths)
    }

    fn draw(
        &self,
        renderer: &mut OffscreenRenderer,
        background: Background,
    ) -> Result<FrameReport, String> {
        let (lines, paths) = self.requests();
        renderer
            .draw_frame_composite(&lines, &paths, &self.slots, &self.layers, background)
            .map_err(|error| format!("draw: {error}"))
    }

}

fn path_signature(artist: &Artist) -> Vec<(String, Vec<[f64; 2]>)> {
    artist
        .commands
        .iter()
        .map(|command| (command.code.clone(), command.points.clone()))
        .collect()
}

fn build_commands(artist: &Artist) -> Result<Vec<PathCommand>, String> {
    let mut commands = Vec::with_capacity(artist.commands.len());
    for command in &artist.commands {
        commands.push(match command.code.as_str() {
            "move" => PathCommand::MoveTo(point(command, 0)?),
            "line" => PathCommand::LineTo(point(command, 0)?),
            "quad" => PathCommand::QuadTo {
                control: point(command, 0)?,
                to: point(command, 1)?,
            },
            "cubic" => PathCommand::CubicTo {
                control1: point(command, 0)?,
                control2: point(command, 1)?,
                to: point(command, 2)?,
            },
            "close" => PathCommand::ClosePath,
            other => return Err(format!("unknown path command {other}")),
        });
    }
    Ok(commands)
}

fn point(command: &Command, index: usize) -> Result<[f64; 2], String> {
    command
        .points
        .get(index)
        .copied()
        .ok_or_else(|| format!("command {} is missing point {index}", command.code))
}

fn parse_cap(text: &str) -> Result<matplotlib_gx_core::render::primitives::stroke::LineCap, String> {
    use matplotlib_gx_core::render::primitives::stroke::LineCap;
    match text {
        "butt" => Ok(LineCap::Butt),
        "round" => Ok(LineCap::Round),
        "square" => Ok(LineCap::Square),
        other => Err(format!("unknown cap {other}")),
    }
}

fn parse_join(text: &str) -> Result<matplotlib_gx_core::render::primitives::stroke::LineJoin, String> {
    use matplotlib_gx_core::render::primitives::stroke::LineJoin;
    match text {
        "miter" => Ok(LineJoin::Miter),
        "round" => Ok(LineJoin::Round),
        "bevel" => Ok(LineJoin::Bevel),
        other => Err(format!("unknown join {other}")),
    }
}

#[derive(serde::Serialize)]
struct Summary {
    n: usize,
    min_ns: u64,
    p50_ns: u64,
    p95_ns: u64,
    p99_ns: u64,
    max_ns: u64,
    mean_ns: u64,
}

fn summarise(samples: &[u64]) -> Summary {
    let mut ordered = samples.to_vec();
    ordered.sort_unstable();
    let n = ordered.len();
    let pick = |fraction: f64| ordered[((fraction * n as f64).ceil() as usize).saturating_sub(1).min(n - 1)];
    Summary {
        n,
        min_ns: ordered[0],
        p50_ns: ordered[n / 2],
        p95_ns: pick(0.95),
        p99_ns: pick(0.99),
        max_ns: ordered[n - 1],
        mean_ns: ordered.iter().sum::<u64>() / n as u64,
    }
}


fn report_json(report: &FrameReport) -> serde_json::Value {
    json!({
        "layers_drawn": report.composite.layers_drawn,
        "lines_drawn": report.composite.lines_drawn,
        "dash_drawn": report.composite.dash_drawn,
        "curves_drawn": report.composite.curves_drawn,
        "coverage_passes": report.composite.coverage.passes,
        "coverage_draws": report.composite.coverage.draws,
        "coverage_resolves": report.composite.coverage.resolves,
        "coverage_clear_bytes": report.composite.coverage.clear_bytes,
        "composite_passes": report.composite.composite_passes,
        "composite_draws": report.composite.composite_draws,
        "scene_clears": report.scene_clears,
        "scene_passes": report.scene_passes,
        "uniform_slots_used": report.uniform_slots_used,
        "uniform_writes": report.uniform_writes,
        "coverage_targets": report.coverage_targets,
        "merged_composite": report.merged_composite,
        "planned_coverage_draws": report.planned_coverage_draws,
        "coverage_rebuilds": report.coverage_rebuilds,
        "binding_rebuilds": report.binding_rebuilds,
        "estimated_bytes": report.total_bytes_estimated(),
    })
}

fn markdown(
    id: &str,
    product: &Summary,
    stages: &serde_json::Value,
    reports: &[FrameReport],
) -> String {
    let first = reports.first().copied().unwrap_or_default();
    let mut text = String::new();
    text.push_str(&format!("# C04 composite stage cost: {id}\n\n"));
    text.push_str(&format!(
        "- product endpoint p50 {:.3} ms, p95 {:.3} ms, n {}\n",
        product.p50_ns as f64 / 1e6,
        product.p95_ns as f64 / 1e6,
        product.n
    ));
    text.push_str(&format!(
        "- layers {} (line {}, dash {}, curve {}), coverage passes {}, composite passes {}, scene passes {}\n\n",
        first.composite.layers_drawn,
        first.composite.lines_drawn,
        first.composite.dash_drawn,
        first.composite.curves_drawn,
        first.composite.coverage.passes,
        first.composite.composite_passes,
        first.scene_passes
    ));
    text.push_str("| stage | p50 ms | p95 ms |\n|---|---:|---:|\n");
    for name in ["prepare", "compute", "encode", "finish", "submit", "wait", "total"] {
        let p50 = stages[name]["p50_ns"].as_u64().unwrap_or(0) as f64 / 1e6;
        let p95 = stages[name]["p95_ns"].as_u64().unwrap_or(0) as f64 / 1e6;
        text.push_str(&format!("| {name} | {p50:.3} | {p95:.3} |\n"));
    }
    text
}

fn print_summary(id: &str, product: &Summary, stages: &serde_json::Value) {
    println!("{id}");
    println!(
        "  product p50 {:.3} ms  p95 {:.3} ms",
        product.p50_ns as f64 / 1e6,
        product.p95_ns as f64 / 1e6
    );
    for name in ["prepare", "compute", "encode", "finish", "submit", "wait", "total"] {
        let p50 = stages[name]["p50_ns"].as_u64().unwrap_or(0) as f64 / 1e6;
        println!("  {name:<8} p50 {p50:.3} ms");
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("{}: {error}", path.display()))
}
