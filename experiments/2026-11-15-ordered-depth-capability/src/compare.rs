//! Three-way image comparison driver (R1.2 gate correction).
//!
//! Usage:
//!
//! ```text
//! ordered-depth-compare <scenes.json> <out-dir> [--source-commit <sha>]
//! ```
//!
//! For each scene this driver renders the same neutral input on both the
//! ordered MSAA depth route and the frozen composite oracle, and writes one PNG
//! per route. The Matplotlib / Agg reference and the MAE / RMSE / changed-pixel
//! / BBox / SSIM / alpha / hard-failure metrics are produced by the Python
//! script `tools/compare_three_way.py`, which reads this driver's manifest.
//!
//! This is an export path: both readbacks submit and wait, so they are the only
//! GPU waits and never share a region with the R1.3 timing endpoint.

#![allow(dead_code)]

#[path = "scene.rs"]
mod scene;
#[path = "util.rs"]
mod util;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use matplotlib_gx_core::draw::clip::ClipTarget;
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget, plan_frame};
use matplotlib_gx_core::model::{
    Line2D, LineData, LineId, LineStyle, Path2D, PathCommand, PathData, PathId,
};
use matplotlib_gx_core::render::composite::{Background, LayerPaint, Paint, Srgba8};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineDash, LineRenderRequest,
    LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use serde_json::json;

use crate::scene::{Artist, Document, Scene, error, parse_cap, parse_color, parse_join};
use crate::util::{Result, encode_png, sha256, write_json, write_new};

const SCHEMA: &str = "gx.ordered_frame.v1";
const LINE_ID_BASE: u64 = 1_000;

struct Options {
    scenes: PathBuf,
    out: PathBuf,
    source_commit: String,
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
    let input_sha256 = sha256(&bytes);
    let document: Document = serde_json::from_slice(&bytes)?;
    if document.schema != SCHEMA {
        return Err(error(format!(
            "unsupported scene schema {}, expected {SCHEMA}",
            document.schema
        )));
    }
    if options.out.join("manifest.json").exists() {
        return Err(error(format!(
            "{} already holds a manifest; use a new output directory",
            options.out.display()
        )));
    }

    let mut records = Vec::new();
    for scene in &document.scenes {
        if !scene.image {
            continue;
        }
        records.push(render_scene(scene, &options.out, &options.source_commit)?);
    }

    write_json(
        &options.out.join("manifest.json"),
        &json!({
            "schema": "gx.three_way.manifest/1",
            "scene_file": options.scenes.to_string_lossy(),
            "scene_file_sha256": input_sha256,
            "source_commit": options.source_commit,
            "scenes": records,
        }),
    )?;
    Ok(())
}

impl Options {
    fn parse() -> Result<Self> {
        let mut args = env::args().skip(1);
        let usage = "usage: <scenes.json> <out-dir> [--source-commit <sha>]";
        let scenes = args.next().ok_or_else(|| error(usage))?;
        let out = args.next().ok_or_else(|| error(usage))?;
        let mut source_commit = "unknown".to_string();
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--source-commit" => {
                    source_commit = args
                        .next()
                        .ok_or_else(|| error("--source-commit needs a value"))?;
                }
                other => return Err(error(format!("unknown argument {other}"))),
            }
        }
        Ok(Self {
            scenes: PathBuf::from(scenes),
            out: PathBuf::from(out),
            source_commit,
        })
    }
}

fn render_scene(scene: &Scene, out: &Path, source_commit: &str) -> Result<serde_json::Value> {
    let frame_spec = &scene.frame;
    let block = scene
        .frames
        .first()
        .ok_or_else(|| error(format!("scene {} has no frame", scene.name)))?;
    let antialiasing = match frame_spec.sample_count {
        1 => Antialiasing::None,
        4 => Antialiasing::Msaa4,
        other => return Err(error(format!("unsupported sample count {other}"))),
    };
    let built = build_frame(scene, block)?;

    // Depth route.
    let mut depth_renderer = OffscreenRenderer::new(RendererConfig {
        width: frame_spec.width,
        height: frame_spec.height,
        background_srgb8: frame_spec.background_srgb8()?,
        antialiasing,
        ..RendererConfig::default()
    })?;
    let depth_requests = line_requests(&built);
    let depth_paths = path_requests(&built);
    // A scene the depth route rejects by design (for example a dashed curve)
    // has no comparable image on any route, so it is recorded as a typed
    // rejection and skipped. The gate reports the route boundary; it never
    // fabricates a depth image for a rejected scene.
    let (depth_report, depth_png) =
        match depth_renderer.draw_frame_depth(&depth_requests, &depth_paths, &built.slots) {
            Ok(report) => {
                let image = depth_renderer
                    .readback_depth()
                    .map_err(|e| error(format!("{}: depth readback failed: {e}", scene.name)))?;
                let png = encode_png(image.rgba, frame_spec.width, frame_spec.height)?;
                (report, png)
            }
            Err(matplotlib_gx_core::render::RenderError::DepthUnsupported(reason)) => {
                return Ok(json!({
                    "scene": scene.name,
                    "width": frame_spec.width,
                    "height": frame_spec.height,
                    "dpi": frame_spec.dpi,
                    "sample_count": frame_spec.sample_count,
                    "background": frame_spec.background,
                    "source_commit": source_commit,
                    "status": "rejected",
                    "rejection": reason.to_string(),
                    "depth": null,
                    "composite": null,
                }));
            }
            Err(other) => {
                return Err(error(format!(
                    "{}: depth frame failed: {other}",
                    scene.name
                )));
            }
        };

    // Composite oracle.
    let mut composite_renderer = OffscreenRenderer::new(RendererConfig {
        width: frame_spec.width,
        height: frame_spec.height,
        background_srgb8: frame_spec.background_srgb8()?,
        antialiasing,
        ..RendererConfig::default()
    })?;
    let layers = composite_layers(&built)?;
    let background = Background {
        color: Srgba8 {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
    };
    let composite_requests = line_requests(&built);
    let composite_paths = path_requests(&built);
    composite_renderer
        .draw_frame_composite(
            &composite_requests,
            &composite_paths,
            &built.slots,
            &layers,
            background,
        )
        .map_err(|e| error(format!("{}: composite frame failed: {e}", scene.name)))?;
    let composite_image = composite_renderer
        .export_composite_scene()
        .map_err(|e| error(format!("{}: composite export failed: {e}", scene.name)))?;
    let composite_png = encode_png(composite_image.rgba, frame_spec.width, frame_spec.height)?;

    let composite_rel = format!("{}/composite.png", scene.name);
    write_new(&out.join(&composite_rel), &composite_png)?;

    let depth_rel = format!("{}/depth.png", scene.name);
    write_new(&out.join(&depth_rel), &depth_png)?;

    Ok(json!({
        "scene": scene.name,
        "width": frame_spec.width,
        "height": frame_spec.height,
        "dpi": frame_spec.dpi,
        "sample_count": frame_spec.sample_count,
        "background": frame_spec.background,
        "source_commit": source_commit,
        "status": "drawn",
        "depth": {
            "path": depth_rel,
            "sha256": sha256(&depth_png),
            "report": {
                "line_draws": depth_report.line_draws,
                "curve_draws": depth_report.curve_draws,
                "dash_draws": depth_report.dash_draws,
                "slots_drawn": depth_report.slots_drawn,
                "slots_total": depth_report.slots_total,
            },
        },
        "composite": {
            "path": composite_rel,
            "sha256": sha256(&composite_png),
        },
    }))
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
