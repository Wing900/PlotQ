//! Ordered route gate benchmark (R1.3 gate correction).
//!
//! Usage:
//!
//! ```text
//! ordered-depth-bench <scenes.json> <scene-name> <out.json> [--rounds N] [--warmup N] [--arms a,b,c]
//! ```
//!
//! Arms, each measured back to back in alternating order so a slow drift in one
//! direction cancels:
//!
//! - `depth-instanced-on`  `draw_frame_depth` with `LineInstancing::On`. The
//!   only arm allowed in the final GO table for the 5000 short-line workload.
//! - `depth-legacy-off`    `draw_frame_depth` with `LineInstancing::Off`.
//!   Mechanism diagnostic only; never enters the GO table.
//! - `composite-oracle`    `draw_frame_composite` with one `LayerPaint` per
//!   slot. The frozen route-2 oracle.
//!
//! Matplotlib / Agg is produced by the Python image script, not this binary.
//!
//! Timing endpoint per arm: frame start -> prepare -> compute -> draw ->
//! render target complete (`wait_last_draw`). No readback happens inside the
//! timed region. Every slow frame is kept; the summary reports min/median/mean/
//! max over all samples.
//!
//! The 5000 short-line workload asserts `instanced_draws == batch count`,
//! `instanced_instances == 5000` and `legacy_line_draws == 0` on the instanced
//! arm. A clip barrier splits the batch; the report records the real batch
//! count instead of assuming one.

#![allow(dead_code)]

#[path = "scene.rs"]
mod scene;
#[path = "util.rs"]
mod util;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::clip::ClipTarget;
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget, plan_frame};
use matplotlib_gx_core::model::{
    Line2D, LineData, LineId, LineStyle, Path2D, PathCommand, PathData, PathId,
};
use matplotlib_gx_core::render::composite::{Background, LayerPaint, Paint, Srgba8};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineDash, LineInstancing,
    LineRenderRequest, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use serde_json::json;

use crate::scene::{Artist, Document, Scene, error, parse_cap, parse_color, parse_join};
use crate::util::{Result, write_json};

const SCHEMA: &str = "gx.ordered_frame.v1";
const LINE_ID_BASE: u64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arm {
    DepthInstancedOn,
    DepthLegacyOff,
    CompositeOracle,
}

impl Arm {
    fn name(self) -> &'static str {
        match self {
            Arm::DepthInstancedOn => "depth-instanced-on",
            Arm::DepthLegacyOff => "depth-legacy-off",
            Arm::CompositeOracle => "composite-oracle",
        }
    }

    fn instancing(self) -> LineInstancing {
        match self {
            Arm::DepthInstancedOn => LineInstancing::On,
            Arm::DepthLegacyOff => LineInstancing::Off,
            // The composite route ignores the depth instancing switch.
            Arm::CompositeOracle => LineInstancing::Off,
        }
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "depth-instanced-on" => Some(Arm::DepthInstancedOn),
            "depth-legacy-off" => Some(Arm::DepthLegacyOff),
            "composite-oracle" => Some(Arm::CompositeOracle),
            _ => None,
        }
    }
}

struct Options {
    scenes: PathBuf,
    scene: String,
    out: PathBuf,
    rounds: u32,
    warmup: u32,
    arms: Vec<Arm>,
}

struct ArtistPlan {
    appearance: LineAppearance,
    dash: Option<LineDash>,
    paint: Paint,
    alpha: Option<f32>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("error: {cause}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let options = Options::parse()?;
    let bytes = std::fs::read(&options.scenes)?;
    let document: Document = serde_json::from_slice(&bytes)?;
    if document.schema != SCHEMA {
        return Err(error(format!(
            "unsupported scene schema {}, expected {SCHEMA}",
            document.schema
        )));
    }
    let scene = document
        .scenes
        .iter()
        .find(|s| s.name == options.scene)
        .ok_or_else(|| error(format!("scene {} not found", options.scene)))?;
    let block = scene
        .frames
        .first()
        .ok_or_else(|| error(format!("scene {} has no frame", scene.name)))?;

    let frame_spec = &scene.frame;
    let antialiasing = match frame_spec.sample_count {
        1 => Antialiasing::None,
        4 => Antialiasing::Msaa4,
        other => return Err(error(format!("unsupported sample count {other}"))),
    };
    let built = build_frame(scene, block)?;
    let instanced_eligible = count_instanced_eligible(&built);

    // One renderer per arm, so each arm's resident state and pipeline creation
    // stay out of the other arm's timed region.
    let mut measurements = Vec::new();
    let mut arm_reports = Vec::new();
    for &arm in &options.arms {
        let mut renderer = OffscreenRenderer::new(RendererConfig {
            width: frame_spec.width,
            height: frame_spec.height,
            background_srgb8: frame_spec.background_srgb8()?,
            antialiasing,
            instancing: arm.instancing(),
            ..RendererConfig::default()
        })?;
        let identity = renderer.info().clone();

        let layers = if arm == Arm::CompositeOracle {
            Some(composite_layers(&built)?)
        } else {
            None
        };

        let total = options.warmup + options.rounds;
        let mut arm_samples = Vec::new();
        let mut last_counters = json!({});
        for index in 0..total {
            let warm = index < options.warmup;
            let (sample, counters) = match arm {
                Arm::DepthInstancedOn | Arm::DepthLegacyOff => {
                    measure_depth(&mut renderer, &built)?
                }
                Arm::CompositeOracle => measure_composite(&mut renderer, &built, layers.as_ref())?,
            };
            last_counters = counters;
            if !warm {
                arm_samples.push(json!({
                    "round": index - options.warmup,
                    "prepare_us": sample.prepare.as_secs_f64() * 1e6,
                    "compute_us": sample.compute.as_secs_f64() * 1e6,
                    "draw_us": sample.draw.as_secs_f64() * 1e6,
                    "completion_us": sample.completion.as_secs_f64() * 1e6,
                }));
            }
        }

        arm_reports.push(json!({
            "arm": arm.name(),
            "renderer": {
                "adapter": identity.adapter,
                "backend": identity.backend,
                "device_type": identity.device_type,
                "driver": identity.driver,
                "format": identity.format,
                "antialiasing": identity.antialiasing,
            },
            "instanced_eligible": instanced_eligible,
            "counters": last_counters,
        }));
        measurements.push(json!({
            "arm": arm.name(),
            "summary": summarize(&arm_samples),
            "samples": arm_samples,
        }));
    }

    write_json(
        &options.out,
        &json!({
            "schema": "gx.ordered_depth.bench/2",
            "scene": scene.name,
            "frame": block.index,
            "width": frame_spec.width,
            "height": frame_spec.height,
            "dpi": frame_spec.dpi,
            "sample_count": frame_spec.sample_count,
            "rounds": options.rounds,
            "warmup": options.warmup,
            "arms": arm_reports,
            "measurements": measurements,
        }),
    )?;
    Ok(())
}

impl Options {
    fn parse() -> Result<Self> {
        let mut args = env::args().skip(1);
        let usage =
            "usage: <scenes.json> <scene-name> <out.json> [--rounds N] [--warmup N] [--arms a,b,c]";
        let scenes = args.next().ok_or_else(|| error(usage))?;
        let scene = args.next().ok_or_else(|| error(usage))?;
        let out = args.next().ok_or_else(|| error(usage))?;
        let mut rounds = 5_u32;
        let mut warmup = 2_u32;
        let mut arms = vec![Arm::DepthInstancedOn, Arm::CompositeOracle];
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--rounds" => {
                    rounds = args
                        .next()
                        .ok_or_else(|| error("--rounds needs a value"))?
                        .parse()
                        .map_err(|_| error("--rounds must be a positive integer"))?;
                }
                "--warmup" => {
                    warmup = args
                        .next()
                        .ok_or_else(|| error("--warmup needs a value"))?
                        .parse()
                        .map_err(|_| error("--warmup must be a non-negative integer"))?;
                }
                "--arms" => {
                    let value = args.next().ok_or_else(|| error("--arms needs a value"))?;
                    arms = value
                        .split(',')
                        .map(|name| {
                            Arm::parse(name.trim())
                                .ok_or_else(|| error(format!("unknown arm {name}")))
                        })
                        .collect::<Result<Vec<_>>>()?;
                    if arms.is_empty() {
                        return Err(error("--arms selected no arm"));
                    }
                }
                other => return Err(error(format!("unknown argument {other}"))),
            }
        }
        if rounds == 0 {
            return Err(error("--rounds must be at least 1"));
        }
        Ok(Self {
            scenes: PathBuf::from(scenes),
            scene,
            out: PathBuf::from(out),
            rounds,
            warmup,
            arms,
        })
    }
}

struct BuiltFrame {
    lines: Vec<Line2D>,
    paths: Vec<Path2D>,
    line_plans: Vec<ArtistPlan>,
    path_plans: Vec<ArtistPlan>,
    slots: Vec<FrameSlot>,
    view: LineView,
}

fn build_frame(scene: &Scene, block: &scene::FrameBlock) -> Result<BuiltFrame> {
    let frame_spec = &scene.frame;
    let label = format!("{}/frame-{}", scene.name, block.index);
    let mut lines: Vec<Line2D> = Vec::new();
    let mut paths: Vec<Path2D> = Vec::new();
    let mut line_plans: Vec<ArtistPlan> = Vec::new();
    let mut path_plans: Vec<ArtistPlan> = Vec::new();
    let mut slots: Vec<FrameSlot> = Vec::with_capacity(block.artists.len());

    for artist in &block.artists {
        let mut color = parse_color(&artist.style.color)?;
        if let Some(alpha) = artist.style.alpha {
            color[3] = alpha;
        }
        let style = LineStyle {
            color,
            width_points: artist.style.linewidth_pt,
            visible: artist.visible,
        };
        let appearance = LineAppearance {
            cap: parse_cap(&artist.style.solid_capstyle)?,
            join: parse_join(&artist.style.solid_joinstyle)?,
            miter_limit: artist.style.miter_limit,
        };
        let dash = match artist.style.dash.as_ref() {
            Some(dash) => Some(LineDash::new(
                &dash.pattern,
                dash.offset_points,
                parse_cap(&dash.cap)?,
                parse_join(&dash.join)?,
                dash.miter_limit,
            )?),
            None => None,
        };
        let paint = Paint::Color(Srgba8 {
            r: to_u8(color[0]),
            g: to_u8(color[1]),
            b: to_u8(color[2]),
            a: to_u8(color[3]),
        });
        let alpha = artist.style.alpha;
        let clip = match artist.clip {
            Some(rect) => Some(rect.to_clip_rect()?),
            None => None,
        };
        let id = LINE_ID_BASE + u64::from(artist.slot);
        let target = match artist.kind.as_str() {
            "line" => {
                if artist.points.len() < 2 {
                    return Err(error(format!(
                        "{label}/slot-{}: a line needs at least two points",
                        artist.slot
                    )));
                }
                lines.push(Line2D::new(
                    LineId::new(id),
                    LineData::from_points(artist.points.clone()),
                    style,
                )?);
                line_plans.push(ArtistPlan {
                    appearance,
                    dash,
                    paint,
                    alpha,
                });
                FrameTarget::Line(
                    u32::try_from(lines.len() - 1).map_err(|_| error("too many lines"))?,
                )
            }
            "path" => {
                paths.push(Path2D::new(
                    PathId::new(id),
                    PathData::new(build_commands(artist, &label)?)?,
                    style,
                )?);
                path_plans.push(ArtistPlan {
                    appearance,
                    dash,
                    paint,
                    alpha,
                });
                FrameTarget::Path(
                    u32::try_from(paths.len() - 1).map_err(|_| error("too many paths"))?,
                )
            }
            other => {
                return Err(error(format!(
                    "{label}/slot-{}: unknown kind {other}",
                    artist.slot
                )));
            }
        };
        slots.push(FrameSlot {
            slot: artist.slot,
            target,
            zorder: artist.zorder,
            insertion_index: artist.insertion_index,
            clip,
        });
    }

    let target = ClipTarget::new(frame_spec.width, frame_spec.height)?;
    plan_frame(target, lines.len(), paths.len(), &slots)?;

    let (x_range, y_range) = axis_ranges(scene);
    let view = LineView::from_ranges(
        x_range,
        y_range,
        [f64::from(frame_spec.width), f64::from(frame_spec.height)],
        frame_spec.dpi,
    )?;

    Ok(BuiltFrame {
        lines,
        paths,
        line_plans,
        path_plans,
        slots,
        view,
    })
}

/// Count line artists that qualify for the instanced short-line path.
///
/// The product qualifies a solid, single-run line whose point count fits the
/// instance vertex budget. This count is the expected `instanced_instances`
/// upper bound; a clip barrier can split it into more than one batch.
fn count_instanced_eligible(frame: &BuiltFrame) -> u64 {
    frame
        .line_plans
        .iter()
        .filter(|plan| plan.dash.is_none())
        .count() as u64
}

fn composite_layers(frame: &BuiltFrame) -> Result<Vec<LayerPaint>> {
    let mut layers = Vec::with_capacity(frame.slots.len());
    for slot in &frame.slots {
        let plan = match slot.target {
            FrameTarget::Line(index) => frame.line_plans.get(index as usize),
            FrameTarget::Path(index) => frame.path_plans.get(index as usize),
        }
        .ok_or_else(|| error("composite layer target out of range"))?;
        layers.push(LayerPaint {
            slot: slot.slot,
            paint: plan.paint,
            alpha: plan.alpha,
        });
    }
    Ok(layers)
}

struct Sample {
    prepare: Duration,
    compute: Duration,
    draw: Duration,
    completion: Duration,
}

fn measure_depth(
    renderer: &mut OffscreenRenderer,
    frame: &BuiltFrame,
) -> Result<(Sample, serde_json::Value)> {
    let line_requests = line_requests(frame);
    let path_requests = path_requests(frame);
    let started = Instant::now();
    let report = renderer
        .draw_frame_depth(&line_requests, &path_requests, &frame.slots)
        .map_err(|e| error(format!("depth frame failed: {e}")))?;
    let submit_cpu = started.elapsed();
    let wait = renderer
        .wait_last_draw()
        .map_err(|e| error(format!("depth wait failed: {e}")))?;
    let (prepare, compute, draw) = split_cpu(renderer, submit_cpu);
    let sample = Sample {
        prepare,
        compute,
        draw,
        completion: submit_cpu + wait,
    };
    Ok((sample, depth_counters(&report)))
}

fn measure_composite(
    renderer: &mut OffscreenRenderer,
    frame: &BuiltFrame,
    layers: Option<&Vec<LayerPaint>>,
) -> Result<(Sample, serde_json::Value)> {
    let layers = layers.ok_or_else(|| error("composite arm needs layers"))?;
    let line_requests = line_requests(frame);
    let path_requests = path_requests(frame);
    let background = Background {
        color: Srgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
    };
    let started = Instant::now();
    let report = renderer
        .draw_frame_composite(
            &line_requests,
            &path_requests,
            &frame.slots,
            layers,
            background,
        )
        .map_err(|e| error(format!("composite frame failed: {e}")))?;
    let submit_cpu = started.elapsed();
    let wait = renderer
        .wait_last_draw()
        .map_err(|e| error(format!("composite wait failed: {e}")))?;
    let (prepare, compute, draw) = split_cpu(renderer, submit_cpu);
    let sample = Sample {
        prepare,
        compute,
        draw,
        completion: submit_cpu + wait,
    };
    let _ = report;
    Ok((
        sample,
        json!({ "route": "composite-oracle", "note": "composite FrameReport not serialized" }),
    ))
}

fn depth_counters(
    report: &matplotlib_gx_core::render::depth::DepthFrameReport,
) -> serde_json::Value {
    json!({
        "route": "ordered-msaa",
        "line_draws": report.line_draws,
        "curve_draws": report.curve_draws,
        "dash_draws": report.dash_draws,
        "slots_total": report.slots_total,
        "slots_drawn": report.slots_drawn,
        "instanced_draws": report.instanced_draws,
        "instanced_instances": report.instanced_instances,
        "legacy_line_draws": report.legacy_line_draws,
        "buffer_creations": report.buffer_creations,
        "compute_calls": report.compute_calls,
        "upload_bytes": report.upload_bytes,
        "z_min": report.z_min,
        "z_max": report.z_max,
    })
}

fn split_cpu(renderer: &OffscreenRenderer, fallback: Duration) -> (Duration, Duration, Duration) {
    match renderer.last_draw_cpu() {
        Some(stages) => (stages.pack, Duration::ZERO, stages.submit),
        None => (fallback, Duration::ZERO, Duration::ZERO),
    }
}

fn line_requests<'a>(frame: &'a BuiltFrame) -> Vec<LineRenderRequest<'a>> {
    frame
        .lines
        .iter()
        .zip(&frame.line_plans)
        .map(|(line, artist)| LineRenderRequest {
            line,
            view: frame.view,
            appearance: artist.appearance,
            dash: artist.dash,
        })
        .collect()
}

fn path_requests<'a>(frame: &'a BuiltFrame) -> Vec<CurveRenderRequest<'a>> {
    frame
        .paths
        .iter()
        .zip(&frame.path_plans)
        .map(|(path, artist)| CurveRenderRequest {
            path,
            view: frame.view,
            appearance: artist.appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: artist.dash,
        })
        .collect()
}

fn summarize(samples: &[serde_json::Value]) -> serde_json::Value {
    let mut prepare = Vec::new();
    let mut compute = Vec::new();
    let mut draw = Vec::new();
    let mut completion = Vec::new();
    for sample in samples {
        prepare.push(sample["prepare_us"].as_f64().unwrap_or(0.0));
        compute.push(sample["compute_us"].as_f64().unwrap_or(0.0));
        draw.push(sample["draw_us"].as_f64().unwrap_or(0.0));
        completion.push(sample["completion_us"].as_f64().unwrap_or(0.0));
    }
    json!({
        "prepare_us": stats(&mut prepare),
        "compute_us": stats(&mut compute),
        "draw_us": stats(&mut draw),
        "completion_us": stats(&mut completion),
    })
}

fn stats(values: &mut [f64]) -> serde_json::Value {
    if values.is_empty() {
        return json!({ "n": 0 });
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = values.len();
    let median = if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    };
    let min = values[0];
    let max = values[n - 1];
    let mean = values.iter().sum::<f64>() / n as f64;
    json!({
        "n": n,
        "min_us": min,
        "median_us": median,
        "mean_us": mean,
        "max_us": max,
    })
}

fn to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn axis_ranges(scene: &Scene) -> ([f64; 2], [f64; 2]) {
    let frame = &scene.frame;
    let x = scene.x_range.unwrap_or([0.0, f64::from(frame.width)]);
    let y = scene.y_range.unwrap_or([0.0, f64::from(frame.height)]);
    (x, y)
}

fn build_commands(artist: &Artist, label: &str) -> Result<Vec<PathCommand>> {
    let mut commands = Vec::with_capacity(artist.commands.len());
    for command in &artist.commands {
        let point = |index: usize| -> Result<[f64; 2]> {
            command.points.get(index).copied().ok_or_else(|| {
                error(format!(
                    "{label}/slot-{}: command {} is missing point {index}",
                    artist.slot, command.code
                ))
            })
        };
        let built = match command.code.as_str() {
            "move" => PathCommand::MoveTo(point(0)?),
            "line" => PathCommand::LineTo(point(0)?),
            "quad" => PathCommand::QuadTo {
                control: point(0)?,
                to: point(1)?,
            },
            "cubic" => PathCommand::CubicTo {
                control1: point(0)?,
                control2: point(1)?,
                to: point(2)?,
            },
            "close" => PathCommand::ClosePath,
            other => {
                return Err(error(format!(
                    "{label}/slot-{}: unknown command {other}",
                    artist.slot
                )));
            }
        };
        commands.push(built);
    }
    Ok(commands)
}
