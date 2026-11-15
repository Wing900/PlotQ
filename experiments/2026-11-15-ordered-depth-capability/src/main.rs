//! Ordered MSAA depth capability matrix.
//!
//! Usage:
//!
//! ```text
//! ordered-depth-capability <scenes.json> <run-dir> [--source-commit <sha>]
//! ```
//!
//! Every frame is prepared once on one `OffscreenRenderer` and drawn through
//! `OffscreenRenderer::draw_frame_depth`, the forced depth entry that never
//! falls back. A frame the depth route rejects is recorded as a typed
//! rejection with its `DepthUnsupported` variant; it is never retried on the
//! composite route. The export is the only pixel readback.
//!
//! The candidate record names the route that actually encoded the frame, so a
//! silent fallback cannot pass as a depth result.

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
use matplotlib_gx_core::render::depth::DepthUnsupported;
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineDash, LineRenderRequest,
    LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use serde_json::json;

use crate::scene::{
    Artist, Document, FrameBlock, FrameSpec, Scene, error, parse_cap, parse_color, parse_join,
    safe_id,
};
use crate::util::{Result, sha256, write_json, write_new};

const SCHEMA: &str = "gx.ordered_frame.v1";
const LINE_ID_BASE: u64 = 1_000;

struct Options {
    scenes: PathBuf,
    run: PathBuf,
    source_commit: String,
}

struct ArtistPlan {
    appearance: LineAppearance,
    dash: Option<LineDash>,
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
    if document.scenes.is_empty() {
        return Err(error("scene file has no scenes"));
    }
    if options.run.join("run.json").exists() {
        return Err(error(format!(
            "{} already holds a run; use a new run directory",
            options.run.display()
        )));
    }

    let mut records = Vec::with_capacity(document.scenes.len());
    for scene in &document.scenes {
        if !safe_id(&scene.name) {
            return Err(error(format!("unsafe scene name {}", scene.name)));
        }
        records.push(render_scene(
            scene,
            &options.run,
            &options.source_commit,
            &input_sha256,
        )?);
    }

    let summary = summarize(&records);
    write_json(
        &options.run.join("run.json"),
        &json!({
            "schema": "gx.ordered_frame.run/1",
            "scene_file": options.scenes.to_string_lossy(),
            "scene_file_sha256": input_sha256,
            "source_commit": options.source_commit,
            "route": "draw_frame_depth",
            "summary": summary,
            "scenes": records,
        }),
    )?;
    Ok(())
}

impl Options {
    fn parse() -> Result<Self> {
        let mut args = env::args().skip(1);
        let scenes = args
            .next()
            .ok_or_else(|| error("usage: <scenes.json> <run-dir> [--source-commit <sha>]"))?;
        let run = args
            .next()
            .ok_or_else(|| error("usage: <scenes.json> <run-dir> [--source-commit <sha>]"))?;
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
            run: PathBuf::from(run),
            source_commit,
        })
    }
}

fn render_scene(
    scene: &Scene,
    run: &Path,
    source_commit: &str,
    input_sha256: &str,
) -> Result<serde_json::Value> {
    if !scene.image {
        return Err(error(format!("{} is not an image scene", scene.name)));
    }
    let frame_spec = &scene.frame;
    let antialiasing = match frame_spec.sample_count {
        1 => Antialiasing::None,
        4 => Antialiasing::Msaa4,
        other => return Err(error(format!("unsupported sample count {other}"))),
    };
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: frame_spec.width,
        height: frame_spec.height,
        background_srgb8: frame_spec.background_srgb8()?,
        antialiasing,
        ..RendererConfig::default()
    })?;
    let identity = renderer_json(renderer.info());

    let mut frames = Vec::with_capacity(scene.frames.len());
    for block in &scene.frames {
        frames.push(render_frame(
            scene,
            block,
            &mut renderer,
            run,
            source_commit,
            input_sha256,
            &identity,
        )?);
    }
    Ok(json!({
        "scene": scene.name,
        "requirement": scene.requirement,
        "purpose": scene.purpose,
        "frame": frame_json(frame_spec),
        "renderer": identity,
        "frames": frames,
    }))
}

#[allow(clippy::too_many_arguments)]
fn render_frame(
    scene: &Scene,
    block: &FrameBlock,
    renderer: &mut OffscreenRenderer,
    run: &Path,
    source_commit: &str,
    input_sha256: &str,
    identity: &serde_json::Value,
) -> Result<serde_json::Value> {
    let frame_spec = &scene.frame;
    let label = format!("{}/frame-{}", scene.name, block.index);

    let mut lines: Vec<Line2D> = Vec::new();
    let mut paths: Vec<Path2D> = Vec::new();
    let mut line_plans: Vec<ArtistPlan> = Vec::new();
    let mut path_plans: Vec<ArtistPlan> = Vec::new();
    let mut slots: Vec<FrameSlot> = Vec::with_capacity(block.artists.len());

    for artist in &block.artists {
        // The depth route reads style alpha.  on the Artist is the
        // composite route's LayerPaint override and must not be used here, so
        // a translucent scene states its alpha in the style color.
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
                line_plans.push(ArtistPlan { appearance, dash });
                FrameTarget::Line(index_u32(lines.len() - 1, &label)?)
            }
            "path" => {
                paths.push(Path2D::new(
                    PathId::new(id),
                    PathData::new(build_commands(artist, &label)?)?,
                    style,
                )?);
                path_plans.push(ArtistPlan { appearance, dash });
                FrameTarget::Path(index_u32(paths.len() - 1, &label)?)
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
    let plan = plan_frame(target, lines.len(), paths.len(), &slots)?;
    let order: Vec<u32> = plan.ordered_slots().to_vec();

    let (x_range, y_range) = axis_ranges(scene);
    let view = LineView::from_ranges(
        x_range,
        y_range,
        [f64::from(frame_spec.width), f64::from(frame_spec.height)],
        frame_spec.dpi,
    )?;
    let line_requests: Vec<LineRenderRequest<'_>> = lines
        .iter()
        .zip(&line_plans)
        .map(|(line, artist)| LineRenderRequest {
            line,
            view,
            appearance: artist.appearance,
            dash: artist.dash,
        })
        .collect();
    let path_requests: Vec<CurveRenderRequest<'_>> = paths
        .iter()
        .zip(&path_plans)
        .map(|(path, artist)| CurveRenderRequest {
            path,
            view,
            appearance: artist.appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: artist.dash,
        })
        .collect();

    let mut record = json!({
        "scene": scene.name,
        "frame": block.index,
        "label": block.label,
        "width": frame_spec.width,
        "height": frame_spec.height,
        "dpi": frame_spec.dpi,
        "source_commit": source_commit,
        "input_sha256": input_sha256,
        "renderer": identity,
        "order": order,
    });

    match renderer.draw_frame_depth(&line_requests, &path_requests, &slots) {
        Ok(report) => {
            let image = renderer.readback_depth()?;
            if image.width != frame_spec.width || image.height != frame_spec.height {
                return Err(error(format!(
                    "{label}: export is {}x{}, target is {}x{}",
                    image.width, image.height, frame_spec.width, frame_spec.height
                )));
            }
            let png = util::encode_png(image.rgba, frame_spec.width, frame_spec.height)?;
            let directory = run
                .join("candidate")
                .join(&scene.name)
                .join(format!("frame-{}", block.index));
            write_new(&directory.join("candidate.png"), &png)?;
            record["route"] = json!("ordered-msaa");
            record["candidate"] = json!(format!(
                "candidate/{}/frame-{}/candidate.png",
                scene.name, block.index
            ));
            record["candidate_sha256"] = json!(sha256(&png));
            record["candidate_bytes"] = json!(png.len());
            record["report"] = json!({
                "color_passes": report.color_passes,
                "resolves": report.resolves,
                "submits": report.submits,
                "line_draws": report.line_draws,
                "curve_draws": report.curve_draws,
                "dash_draws": report.dash_draws,
                "slots_total": report.slots_total,
                "slots_drawn": report.slots_drawn,
                "z_min": report.z_min,
                "z_max": report.z_max,
                "planned_draws": report.planned_draws,
                "upload_bytes": report.upload_bytes,
                "buffer_creations": report.buffer_creations,
                "compute_calls": report.compute_calls,
                "target_bytes": report.target_bytes,
                "rank_cap": report.rank_cap,
            });
        }
        Err(matplotlib_gx_core::render::RenderError::DepthUnsupported(reason)) => {
            record["route"] = json!(format!("rejected:{}", variant_name(reason)));
            record["rejection"] = json!({
                "variant": variant_name(reason),
                "message": reason.to_string(),
            });
        }
        Err(other) => {
            return Err(error(format!("{label}: depth frame failed: {other}")));
        }
    }

    let directory = run
        .join("candidate")
        .join(&scene.name)
        .join(format!("frame-{}", block.index));
    write_json(&directory.join("gx-render.json"), &record)?;
    Ok(record)
}

fn variant_name(reason: DepthUnsupported) -> &'static str {
    match reason {
        DepthUnsupported::SampleCount { .. } => "sample-count",
        DepthUnsupported::DashCurve { .. } => "dash-curve",
        DepthUnsupported::ArtistLimit { .. } => "artist-limit",
        DepthUnsupported::SlotCount { .. } => "slot-count",
        DepthUnsupported::LayerOverride { .. } => "layer-override",
    }
}

fn summarize(records: &[serde_json::Value]) -> serde_json::Value {
    let mut drawn = 0_u32;
    let mut rejected = 0_u32;
    let mut failed = 0_u32;
    let mut dash_draws = 0_u64;
    let mut rejections: Vec<serde_json::Value> = Vec::new();
    for scene in records {
        let frames = scene["frames"].as_array().cloned().unwrap_or_default();
        for frame in frames {
            match frame["route"].as_str().unwrap_or("") {
                "ordered-msaa" => {
                    drawn += 1;
                    dash_draws += frame["report"]["dash_draws"].as_u64().unwrap_or(0);
                }
                route if route.starts_with("rejected:") => {
                    rejected += 1;
                    rejections.push(json!({
                        "scene": frame["scene"],
                        "frame": frame["frame"],
                        "variant": frame["rejection"]["variant"],
                    }));
                }
                _ => failed += 1,
            }
        }
    }
    json!({
        "frames_drawn": drawn,
        "frames_rejected": rejected,
        "frames_failed": failed,
        "dash_draws_total": dash_draws,
        "rejections": rejections,
    })
}

fn renderer_json(info: &matplotlib_gx_core::render::RendererInfo) -> serde_json::Value {
    json!({
        "adapter": info.adapter.clone(),
        "backend": info.backend.clone(),
        "device_type": info.device_type.clone(),
        "driver": info.driver.clone(),
        "driver_info": info.driver_info.clone(),
        "format": info.format.clone(),
        "sample_count": info.sample_count,
        "antialiasing": info.antialiasing.clone(),
        "mapping": info.mapping.clone(),
    })
}

fn frame_json(frame: &FrameSpec) -> serde_json::Value {
    json!({
        "width": frame.width,
        "height": frame.height,
        "dpi": frame.dpi,
        "sample_count": frame.sample_count,
        "background": frame.background,
    })
}

/// Data ranges one scene declares, defaulting to the pixel rectangle.
///
/// A scene that wants a reversed axis names its ranges; every other scene keeps
/// the identity range, so a point in display pixels maps to the same pixel.
fn axis_ranges(scene: &Scene) -> ([f64; 2], [f64; 2]) {
    let frame = &scene.frame;
    let x = scene.x_range.unwrap_or([0.0, f64::from(frame.width)]);
    let y = scene.y_range.unwrap_or([0.0, f64::from(frame.height)]);
    (x, y)
}

fn index_u32(index: usize, label: &str) -> Result<u32> {
    u32::try_from(index).map_err(|_| error(format!("{label}: artist index overflow")))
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
