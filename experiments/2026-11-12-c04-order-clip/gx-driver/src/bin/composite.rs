//! C04 transparent composite candidate entry.
//!
//! Usage:
//!
//! ```text
//! c04-composite-driver <composite-scenes.json> <run-dir> --source-commit <sha>
//! ```
//!
//! Every frame is prepared once on one `OffscreenRenderer`, encoded through
//! `OffscreenRenderer::draw_frame_composite`, and exported with
//! `OffscreenRenderer::export_composite_scene`. The export is the only pixel
//! readback; drawing itself performs none. Every write is create-new.
//!
//! After the image scenes, the driver records a fixed set of state checks that
//! cannot be expressed as a single frame: export before any draw, a rejected
//! frame followed by a retry, a renderer replacement at another size, and a
//! transparent-background export. Results go to `candidate/state-checks.json`.

#![allow(dead_code)]

#[path = "../identity.rs"]
mod identity;
#[path = "../scene.rs"]
mod scene;
#[path = "../util.rs"]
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
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, RendererInfo};
use serde_json::json;

use crate::scene::{
    Artist, Document, FrameBlock, FrameSpec, Scene, error, parse_cap, parse_color, parse_join,
    parse_rgb, safe_id,
};
use crate::util::{Result, sha256, write_json, write_new};

const COMPOSITE_SCHEMA: &str = "gx.c04.composite_image_scenes/1";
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
    let before = identity::snapshot(&options.scenes)?;
    if before.input_sha256 != input_sha256 {
        return Err(error(
            "scene input changed between the first read and the identity snapshot",
        ));
    }
    let document: Document = serde_json::from_slice(&bytes)?;
    if document.schema != COMPOSITE_SCHEMA {
        return Err(error(format!(
            "unsupported scene schema {}, expected {COMPOSITE_SCHEMA}",
            document.schema
        )));
    }
    if document.scenes.is_empty() {
        return Err(error("scene file has no scenes"));
    }

    let candidate_root = options.run.join("candidate");
    if candidate_root.join("run.json").exists() {
        return Err(error(format!(
            "{} already holds a candidate run; use a new run directory",
            candidate_root.display()
        )));
    }

    let mut scene_records = Vec::with_capacity(document.scenes.len());
    for scene in &document.scenes {
        if !safe_id(&scene.name) {
            return Err(error(format!("unsafe scene name {}", scene.name)));
        }
        scene_records.push(render_scene(
            scene,
            &options.run,
            &options.source_commit,
            &input_sha256,
        )?);
    }

    let checks = state_checks(&options.run)?;
    let check_count = checks.len();
    let after = identity::snapshot(&options.scenes)?;
    let verified = if before.same_as(&after) {
        "unchanged"
    } else {
        "changed"
    };
    write_json(
        &candidate_root.join("run.json"),
        &json!({
            "schema": "gx.c04.composite_candidate/2",
            "scenes_sha256": input_sha256,
            "source_commit": options.source_commit,
            "source_identity": {
                "kind": "content-tree/1",
                "commit_label": options.source_commit,
                "commit_label_role": "caller-supplied label; the working tree may be uncommitted, so these content hashes identify what was compiled",
                "before": before.json(),
                "after": after.json(),
                "verified": verified,
            },
            "executable_sha256": sha256(&std::fs::read(std::env::current_exe()?)?),
            "scenes": scene_records,
        }),
    )?;
    println!(
        "wrote {} candidate scene(s) and {check_count} state check(s) under {}",
        document.scenes.len(),
        candidate_root.display()
    );
    if verified == "changed" {
        return Err(error(
            "source, lockfile or scene input changed during the run; this evidence is not bound to one content identity",
        ));
    }
    Ok(())
}

impl Options {
    fn parse() -> Result<Self> {
        let mut scenes: Option<PathBuf> = None;
        let mut run: Option<PathBuf> = None;
        let mut source_commit: Option<String> = None;
        let mut arguments = env::args_os().skip(1);
        while let Some(argument) = arguments.next() {
            if argument == "--source-commit" {
                let value = arguments
                    .next()
                    .ok_or_else(|| error("--source-commit needs a value"))?;
                source_commit = Some(require_commit(&value)?);
                continue;
            }
            if scenes.is_none() {
                scenes = Some(PathBuf::from(argument));
            } else if run.is_none() {
                run = Some(PathBuf::from(argument));
            } else {
                return Err(error(format!(
                    "unexpected extra argument {}",
                    Path::new(&argument).display()
                )));
            }
        }
        Ok(Self {
            scenes: scenes.ok_or_else(|| error("missing <composite-scenes.json>"))?,
            run: run.ok_or_else(|| error("missing <run-dir>"))?,
            source_commit: source_commit
                .ok_or_else(|| error("--source-commit <sha> is required"))?,
        })
    }
}

fn require_commit(value: &std::ffi::OsStr) -> Result<String> {
    let text = value
        .to_str()
        .ok_or_else(|| error("--source-commit must be ASCII"))?;
    if text.len() != 40 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(error(format!(
            "--source-commit must be a 40-character hex commit, got {text}"
        )));
    }
    Ok(text.to_ascii_lowercase())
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
    let background = background_of(frame_spec)?;

    let mut frames = Vec::with_capacity(scene.frames.len());
    for block in &scene.frames {
        frames.push(render_frame(
            scene,
            block,
            &mut renderer,
            background,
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
    background: Background,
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
    let mut layers: Vec<LayerPaint> = Vec::with_capacity(block.artists.len());

    for artist in &block.artists {
        let style = LineStyle {
            color: parse_color(&artist.style.color)?,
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
        if artist.kind == "path" && dash.is_some() {
            return Err(error(format!(
                "{label}/slot-{}: dashes are rejected for curve paths",
                artist.slot
            )));
        }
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
        let [r, g, b] = parse_rgb(&artist.style.color)?;
        layers.push(LayerPaint {
            slot: artist.slot,
            paint: Paint::Color(Srgba8 { r, g, b, a: 255 }),
            alpha: artist.alpha,
        });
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
    if !block.expected.order.is_empty() && block.expected.order != order {
        return Err(error(format!(
            "{label}: resolved order {order:?} differs from declared {:?}",
            block.expected.order
        )));
    }

    let view = LineView::from_ranges(
        [0.0, f64::from(frame_spec.width)],
        [0.0, f64::from(frame_spec.height)],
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
            dash: None,
        })
        .collect();

    let report = renderer.draw_frame_composite(
        &line_requests,
        &path_requests,
        &slots,
        &layers,
        background,
    )?;
    let image = renderer.export_composite_scene()?;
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

    let relative = format!(
        "candidate/{}/frame-{}/candidate.png",
        scene.name, block.index
    );
    let record = json!({
        "scene": scene.name,
        "frame": block.index,
        "label": block.label,
        "candidate": relative,
        "candidate_sha256": sha256(&png),
        "candidate_bytes": png.len(),
        "width": frame_spec.width,
        "height": frame_spec.height,
        "dpi": frame_spec.dpi,
        "source_commit": source_commit,
        "input_sha256": input_sha256,
        "renderer": identity,
        "route": "draw_frame_composite",
        "order": order,
        "layers": layers.iter().map(|layer| json!({
            "slot": layer.slot,
            "alpha": layer.alpha,
            "paint": paint_hex(layer.paint),
        })).collect::<Vec<_>>(),
        "report": {
            "scene_clears": report.scene_clears,
            "scene_passes": report.scene_passes,
            "planned_coverage_draws": report.planned_coverage_draws,
            "skipped_zero_alpha": report.skipped_zero_alpha,
            "skipped_empty_clip": report.skipped_empty_clip,
            "uniform_slots_used": report.uniform_slots_used,
        },
    });
    write_json(&directory.join("gx-render.json"), &record)?;
    Ok(record)
}

fn paint_hex(paint: Paint) -> String {
    match paint {
        Paint::Color(color) => format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b),
        Paint::None => "none".to_string(),
    }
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
        commands.push(match command.code.as_str() {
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
            other => return Err(error(format!("{label}: unknown command {other}"))),
        });
    }
    Ok(commands)
}

fn index_u32(value: usize, label: &str) -> Result<u32> {
    u32::try_from(value).map_err(|_| error(format!("{label}: index {value} exceeds u32")))
}

fn background_of(spec: &FrameSpec) -> Result<Background> {
    let [r, g, b] = parse_rgb(&spec.background)?;
    Ok(Background {
        color: Srgba8 { r, g, b, a: 255 },
    })
}

fn renderer_json(info: &RendererInfo) -> serde_json::Value {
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

fn frame_json(spec: &FrameSpec) -> serde_json::Value {
    json!({
        "width": spec.width,
        "height": spec.height,
        "dpi": spec.dpi,
        "sample_count": spec.sample_count,
        "background": spec.background.clone(),
    })
}

/// Fixed state checks that a single frame cannot express.
fn state_checks(run: &Path) -> Result<Vec<serde_json::Value>> {
    let mut checks = Vec::new();

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 96,
        height: 64,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    checks.push(json!({
        "name": "export_before_draw",
        "outcome": describe(renderer.export_composite_scene()),
    }));

    let (line, view) = simple_line()?;
    let slot = FrameSlot {
        slot: 0,
        target: FrameTarget::Line(0),
        zorder: 0.0,
        insertion_index: 0,
        clip: None,
    };
    let lines = [LineRenderRequest {
        line: &line,
        view,
        appearance: LineAppearance::default(),
        dash: None,
    }];
    let refused = renderer.draw_frame_composite(&lines, &[], &[slot], &[], Background::WHITE);
    checks.push(json!({
        "name": "missing_layer_frame_is_rejected",
        "outcome": describe(refused),
    }));
    checks.push(json!({
        "name": "export_after_rejected_frame",
        "outcome": describe(renderer.export_composite_scene()),
    }));

    let opaque = LayerPaint {
        slot: 0,
        paint: Paint::Color(Srgba8 {
            r: 214,
            g: 39,
            b: 40,
            a: 255,
        }),
        alpha: None,
    };
    let retried = renderer.draw_frame_composite(&lines, &[], &[slot], &[opaque], Background::WHITE);
    let retry_label = describe(retried);
    match renderer.export_composite_scene() {
        Ok(image) => checks.push(json!({
            "name": "plan_rejection_then_same_revision_retry",
            "scope": "plan rejection before prepare/compute; the post-compute abort/retry contract is covered by the ignored DX12 test render::offscreen::composite::tests::abort_after_compute_retries_dash_and_curve_to_the_control_image",
            "draw": retry_label,
            "export": format!("{}x{}", image.width, image.height),
            "bytes": image.rgba.len(),
        })),
        Err(error) => checks.push(json!({
            "name": "plan_rejection_then_same_revision_retry",
            "scope": "plan rejection before prepare/compute; the post-compute abort/retry contract is covered by the ignored DX12 test render::offscreen::composite::tests::abort_after_compute_retries_dash_and_curve_to_the_control_image",
            "draw": retry_label,
            "export": error.to_string(),
        })),
    }

    let mut resized = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 96,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let resized_draw =
        resized.draw_frame_composite(&lines, &[], &[slot], &[opaque], Background::WHITE);
    let resized_label = describe(resized_draw);
    match resized.export_composite_scene() {
        Ok(image) => checks.push(json!({
            "name": "renderer_replaced_at_another_size",
            "draw": resized_label,
            "export": format!("{}x{}", image.width, image.height),
        })),
        Err(error) => checks.push(json!({
            "name": "renderer_replaced_at_another_size",
            "draw": resized_label,
            "export": error.to_string(),
        })),
    }

    let mut transparent = OffscreenRenderer::new(RendererConfig {
        width: 64,
        height: 48,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let half = LayerPaint {
        slot: 0,
        paint: Paint::Color(Srgba8 {
            r: 214,
            g: 39,
            b: 40,
            a: 255,
        }),
        alpha: Some(0.5),
    };
    let transparent_draw =
        transparent.draw_frame_composite(&lines, &[], &[slot], &[half], Background::TRANSPARENT);
    let transparent_label = describe(transparent_draw);
    match transparent.export_composite_scene() {
        Ok(image) => {
            let zero = image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[3] == 0)
                .count();
            let mut best: Option<(usize, u8)> = None;
            for (index, pixel) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
                if best.is_none_or(|(_, alpha)| pixel[3] > alpha) {
                    best = Some((index, pixel[3]));
                }
            }
            checks.push(json!({
                "name": "transparent_background_export",
                "draw": transparent_label,
                "alpha_zero_pixels": zero,
                "max_alpha": best.map(|(_, alpha)| alpha),
                "max_alpha_pixel": best.map(|(index, alpha)| {
                    let pixel = &image.rgba[index * 4..index * 4 + 4];
                    json!({
                        "x": index % image.width as usize,
                        "y": index / image.width as usize,
                        "rgba": [pixel[0], pixel[1], pixel[2], alpha],
                    })
                }),
            }));
        }
        Err(error) => checks.push(json!({
            "name": "transparent_background_export",
            "draw": transparent_label,
            "export": error.to_string(),
        })),
    }

    write_json(
        &run.join("candidate").join("state-checks.json"),
        &json!({
            "schema": "gx.c04.composite_state_checks/2",
            "checks": checks,
        }),
    )?;
    Ok(checks)
}

fn describe<T, E: std::fmt::Display>(result: std::result::Result<T, E>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(error) => error.to_string(),
    }
}

fn simple_line() -> Result<(Line2D, LineView)> {
    let line = Line2D::new(
        LineId::new(LINE_ID_BASE),
        LineData::from_points(vec![[8.0, 16.0], [88.0, 16.0]]),
        LineStyle {
            color: [0.84, 0.15, 0.16, 1.0],
            width_points: 4.0,
            visible: true,
        },
    )?;
    let view = LineView::from_ranges([0.0, 96.0], [0.0, 64.0], [96.0, 64.0], 100.0)?;
    Ok((line, view))
}
