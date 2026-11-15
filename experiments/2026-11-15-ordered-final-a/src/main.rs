//! Transparent stroke RGBA matrix for the ordered MSAA depth route.
//!
//! Usage:
//!
//! ```text
//! ordered-final-alpha <scenes.json> <run-dir> [--source-commit <sha>]
//! ```
//!
//! For every scene this driver renders the same neutral input twice:
//!
//! - the ordered MSAA depth route through `draw_frame_depth`, exporting the
//!   **straight** RGBA image with `readback_depth_straight`;
//! - the frozen composite oracle through `draw_frame_composite`, exporting its
//!   straight RGBA image.
//!
//! It then checks the premultiply invariants on the depth store itself:
//!
//! 1. every stored channel is `<=` its stored alpha (a premultiplied value
//!    cannot exceed alpha);
//! 2. the straight export is the exact inverse of the stored premultiply, so
//!    re-premultiplying the exported pixel reproduces the stored byte within the
//!    quantization step;
//! 3. a zero-alpha pixel exports as `(0, 0, 0, 0)`.
//!
//! The readbacks are the only GPU waits. Nothing here is a timing endpoint.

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
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RenderImage, RendererConfig};
use serde_json::json;

use crate::scene::{Artist, Document, Scene, error, parse_cap, parse_color, parse_join};
use crate::util::{Result, encode_png, sha256, write_json, write_new};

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
    if options.run.join("manifest.json").exists() {
        return Err(error(format!(
            "{} already holds a manifest; use a new output directory",
            options.run.display()
        )));
    }

    let mut records = Vec::with_capacity(document.scenes.len());
    for scene in &document.scenes {
        records.push(render_scene(
            scene,
            &options.run,
            &options.source_commit,
            &input_sha256,
        )?);
    }

    let summary = summarize(&records);
    write_json(
        &options.run.join("manifest.json"),
        &json!({
            "schema": "gx.ordered_final_alpha.manifest/1",
            "scene_file": options.scenes.to_string_lossy(),
            "scene_file_sha256": input_sha256,
            "source_commit": options.source_commit,
            "summary": summary,
            "scenes": records,
        }),
    )?;
    Ok(())
}

impl Options {
    fn parse() -> Result<Self> {
        let mut args = env::args().skip(1);
        let usage = "usage: <scenes.json> <run-dir> [--source-commit <sha>]";
        let scenes = args.next().ok_or_else(|| error(usage))?;
        let run = args.next().ok_or_else(|| error(usage))?;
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
    let background = frame_spec.background_srgb8()?;
    let built = build_frame(scene, block)?;

    // Depth route, straight export.
    let mut depth_renderer = OffscreenRenderer::new(RendererConfig {
        width: frame_spec.width,
        height: frame_spec.height,
        background_srgb8: background,
        antialiasing,
        ..RendererConfig::default()
    })?;
    let depth_requests = line_requests(&built);
    let depth_paths = path_requests(&built);
    let depth_report = depth_renderer.draw_frame_depth(&depth_requests, &depth_paths, &built.slots)?;
    let stored = depth_renderer.readback_depth()?;
    let straight = depth_renderer.readback_depth_straight()?;
    let invariants = check_invariants(&stored, &straight);

    let depth_png = encode_png(straight.rgba.clone(), frame_spec.width, frame_spec.height)?;
    let depth_rel = format!("{}/depth.png", scene.name);
    write_new(&run.join(&depth_rel), &depth_png)?;
    let stored_rel = format!("{}/depth-stored.png", scene.name);
    let stored_png = encode_png(stored.rgba.clone(), frame_spec.width, frame_spec.height)?;
    write_new(&run.join(&stored_rel), &stored_png)?;

    // Composite oracle, straight export.
    let mut composite_renderer = OffscreenRenderer::new(RendererConfig {
        width: frame_spec.width,
        height: frame_spec.height,
        background_srgb8: background,
        antialiasing,
        ..RendererConfig::default()
    })?;
    let layers = composite_layers(&built);
    let composite_background = Background {
        color: Srgba8 {
            r: background[0],
            g: background[1],
            b: background[2],
            a: background[3],
        },
    };
    let composite_requests = line_requests(&built);
    let composite_paths = path_requests(&built);
    composite_renderer.draw_frame_composite(
        &composite_requests,
        &composite_paths,
        &built.slots,
        &layers,
        composite_background,
    )?;
    let composite_image = composite_renderer.export_composite_scene()?;
    let composite_png = encode_png(
        composite_image.rgba.clone(),
        frame_spec.width,
        frame_spec.height,
    )?;
    let composite_rel = format!("{}/composite.png", scene.name);
    write_new(&run.join(&composite_rel), &composite_png)?;

    let comparison = compare_straight(&straight, &composite_image);

    Ok(json!({
        "scene": scene.name,
        "requirement": scene.requirement,
        "purpose": scene.purpose,
        "width": frame_spec.width,
        "height": frame_spec.height,
        "dpi": frame_spec.dpi,
        "sample_count": frame_spec.sample_count,
        "background": frame_spec.background,
        "background_alpha": frame_spec.background_alpha,
        "transparent": frame_spec.is_transparent(),
        "source_commit": source_commit,
        "input_sha256": input_sha256,
        "status": "drawn",
        "depth": {
            "path": depth_rel,
            "sha256": sha256(&depth_png),
            "stored_path": stored_rel,
            "stored_sha256": sha256(&stored_png),
            "report": {
                "color_passes": depth_report.color_passes,
                "resolves": depth_report.resolves,
                "submits": depth_report.submits,
                "line_draws": depth_report.line_draws,
                "curve_draws": depth_report.curve_draws,
                "dash_draws": depth_report.dash_draws,
                "slots_total": depth_report.slots_total,
                "slots_drawn": depth_report.slots_drawn,
            },
            "invariants": invariants,
        },
        "composite": {
            "path": composite_rel,
            "sha256": sha256(&composite_png),
        },
        "depth_vs_composite": comparison,
    }))
}

/// Premultiply invariants checked on the stored depth bytes.
///
/// The MSAA target stores sRGB-encoded premultiplied bytes: the fragment stage
/// writes `encoded * alpha`, the premultiplied Source-over blend accumulates
/// it, and the resolve averages each channel of the four samples with no alpha
/// division. The straight export is that store divided by alpha once.
///
/// Three properties must hold for every pixel:
///
/// 1. every stored channel is `<=` its stored alpha, because a premultiplied
///    value cannot exceed alpha;
/// 2. a zero-alpha pixel exports as `(0, 0, 0, 0)`, the only straight color
///    that carries no information;
/// 3. re-premultiplying the straight export reproduces the stored byte within
///    the quantization step the forward multiply introduced.
fn check_invariants(stored: &RenderImage, straight: &RenderImage) -> serde_json::Value {
    let mut channel_exceeds_alpha = 0_u64;
    let mut zero_alpha_not_black = 0_u64;
    let mut round_trip_violations = 0_u64;
    let mut max_round_trip_error = 0_i32;
    let mut transparent_pixels = 0_u64;
    let mut opaque_pixels = 0_u64;
    let mut partial_pixels = 0_u64;

    for (stored_pixel, straight_pixel) in stored
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(straight.rgba.as_chunks::<4>().0.iter())
    {
        let alpha = stored_pixel[3];
        match alpha {
            0 => transparent_pixels += 1,
            255 => opaque_pixels += 1,
            _ => partial_pixels += 1,
        }
        if stored_pixel[..3]
            .iter()
            .any(|&channel| channel > alpha && alpha != 255)
        {
            channel_exceeds_alpha += 1;
        }
        if alpha == 0 && straight_pixel != &[0, 0, 0, 0] {
            zero_alpha_not_black += 1;
        }
        // Re-premultiply the straight export and compare with the stored byte.
        for channel in 0..3 {
            let expected =
                (u32::from(straight_pixel[channel]) * u32::from(alpha) + 127) / 255;
            let error = i32::from(stored_pixel[channel]) - expected as i32;
            let error = error.abs();
            if error > 1 {
                round_trip_violations += 1;
            }
            max_round_trip_error = max_round_trip_error.max(error);
        }
    }

    json!({
        "channel_exceeds_alpha": channel_exceeds_alpha,
        "zero_alpha_not_black": zero_alpha_not_black,
        "round_trip_violations": round_trip_violations,
        "max_round_trip_error": max_round_trip_error,
        "transparent_pixels": transparent_pixels,
        "partial_pixels": partial_pixels,
        "opaque_pixels": opaque_pixels,
        "holds": channel_exceeds_alpha == 0
            && zero_alpha_not_black == 0
            && round_trip_violations == 0,
    })
}

/// Straight RGBA comparison between the depth export and the composite export.
fn compare_straight(depth: &RenderImage, composite: &RenderImage) -> serde_json::Value {
    let mut max_abs = 0_i32;
    let mut total = 0_u64;
    let mut changed = 0_u64;
    let mut alpha_max_abs = 0_i32;
    let mut count = 0_u64;
    for (left, right) in depth
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(composite.rgba.as_chunks::<4>().0.iter())
    {
        let mut pixel_changed = false;
        for channel in 0..4 {
            let error = (i32::from(left[channel]) - i32::from(right[channel])).abs();
            max_abs = max_abs.max(error);
            total += error as u64;
            if channel == 3 {
                alpha_max_abs = alpha_max_abs.max(error);
            }
            if error > 0 {
                pixel_changed = true;
            }
        }
        if pixel_changed {
            changed += 1;
        }
        count += 1;
    }
    let mean_abs = if count == 0 {
        0.0
    } else {
        total as f64 / (count as f64 * 4.0)
    };
    json!({
        "max_channel_abs": max_abs,
        "max_alpha_abs": alpha_max_abs,
        "mean_channel_abs": mean_abs,
        "changed_pixels": changed,
        "pixel_count": count,
        "identical": max_abs == 0,
    })
}

fn summarize(records: &[serde_json::Value]) -> serde_json::Value {
    let mut transparent = 0_u32;
    let mut invariant_failures = 0_u32;
    let mut byte_identical = 0_u32;
    let mut partial_alpha_scenes = 0_u32;
    for record in records {
        if record["transparent"].as_bool() == Some(true) {
            transparent += 1;
        }
        if record["depth"]["invariants"]["holds"].as_bool() != Some(true) {
            invariant_failures += 1;
        }
        if record["depth_vs_composite"]["identical"].as_bool() == Some(true) {
            byte_identical += 1;
        }
        if record["depth"]["invariants"]["partial_pixels"]
            .as_u64()
            .unwrap_or(0)
            > 0
        {
            partial_alpha_scenes += 1;
        }
    }
    json!({
        "scenes": records.len(),
        "transparent_scenes": transparent,
        "scenes_with_partial_alpha": partial_alpha_scenes,
        "invariant_failures": invariant_failures,
        "depth_composite_byte_identical": byte_identical,
    })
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
        // The composite oracle keeps the artist alpha as an override; the depth
        // route reads the same value from `LineStyle.color[3]`. Both must see
        // the same resolved alpha, so the override is the style alpha and the
        // style color carries it too.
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
                FrameTarget::Line(index_u32(lines.len() - 1, &label)?)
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

fn composite_layers(frame: &BuiltFrame) -> Vec<LayerPaint> {
    frame
        .slots
        .iter()
        .map(|slot| {
            let plan = match slot.target {
                FrameTarget::Line(index) => frame.line_plans.get(index as usize),
                FrameTarget::Path(index) => frame.path_plans.get(index as usize),
            };
            match plan {
                Some(plan) => LayerPaint {
                    slot: slot.slot,
                    paint: plan.paint,
                    alpha: plan.alpha,
                },
                None => LayerPaint {
                    slot: slot.slot,
                    paint: Paint::None,
                    alpha: None,
                },
            }
        })
        .collect()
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

fn index_u32(value: usize, label: &str) -> Result<u32> {
    u32::try_from(value).map_err(|_| error(format!("{label}: too many artists")))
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
