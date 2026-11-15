//! C04 composite paired benchmark: candidate side.
//!
//! Usage:
//!
//! ```text
//! c04-composite-paired <timing-workload.json> <new-output.json> [--verify-png <path>]
//! ```
//!
//! The measured endpoint is update -> render-target completion: the timer spans
//! the state update, [`OffscreenRenderer::draw_frame_composite`] and
//! [`OffscreenRenderer::wait_for_last_draw`]. Nothing is read back, exported,
//! encoded to PNG, written to disk inside the loop, or presented.
//!
//! The loop starts on `artists` and commits `artists_alt` on the next frame,
//! then alternates. Both sides derive a per-artist change mask from the two
//! states before timing starts and, inside the timed region, apply only the
//! fields that actually change (`data`, `path`, `alpha`). The per-frame update
//! counts are recorded so the runner can prove both sides performed the same
//! actions; a model rebuild never enters the measured region.
//!
//! Release builds only: `debug_assertions` is rejected because an unoptimised
//! binary measures the compiler, not this renderer.

#![allow(dead_code)]

#[path = "../identity.rs"]
mod identity;
#[path = "../scene.rs"]
mod scene;
#[path = "../util.rs"]
mod util;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::{Command as ProcessCommand, ExitCode};
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::clip::ClipTarget;
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget, plan_frame};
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

use crate::scene::{
    Artist, Command, FrameSpec, error, parse_cap, parse_color, parse_join, parse_rgb,
};
use crate::util::{Result, sha256, write_new};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Line,
    Path,
}

struct Entry {
    slot: u32,
    kind: Kind,
    model: usize,
    appearance: LineAppearance,
    dash: Option<LineDash>,
}

#[derive(Clone, Copy, Default)]
struct UpdateCounts {
    data: u32,
    path: u32,
    alpha: u32,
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
    if cfg!(debug_assertions) {
        return Err(error("the paired benchmark requires a release build"));
    }
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let (input, output, verify_png) = match arguments.as_slice() {
        [input, output] => (input, output, None),
        [input, output, flag, png] if flag == "--verify-png" => (input, output, Some(png)),
        _ => {
            return Err(error(
                "usage: c04-composite-paired <timing-workload.json> <new-output.json> [--verify-png <path>]",
            ));
        }
    };
    let input_path = PathBuf::from(input);
    let output_path = PathBuf::from(output);
    let verify_png = verify_png.map(PathBuf::from);
    if output_path.exists() {
        return Err(error(format!(
            "{} already exists; paired evidence is never overwritten",
            output_path.display()
        )));
    }
    let bytes = fs::read(&input_path)?;
    let input_sha256 = sha256(&bytes);
    let before = identity::snapshot(&input_path)?;
    if before.input_sha256 != input_sha256 {
        return Err(error(
            "workload changed between the first read and the identity snapshot",
        ));
    }
    let workload: Workload = serde_json::from_slice(&bytes)?;
    validate(&workload)?;

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: workload.frame.width,
        height: workload.frame.height,
        background_srgb8: workload.frame.background_srgb8()?,
        antialiasing: antialiasing(&workload)?,
        ..RendererConfig::default()
    })?;
    let background = background(&workload)?;
    let mut resident = Scene::new(&workload)?;
    let frames = workload.warmup_frames + workload.measured_frames;
    let mut samples = Vec::with_capacity(workload.measured_frames);
    let mut work = Vec::with_capacity(workload.measured_frames);
    let mut update_counts = Vec::with_capacity(workload.measured_frames);
    let mut state = false;

    for index in 0..frames {
        let alternate = index % 2 == 1;
        let started = Instant::now();
        let mut counts = UpdateCounts::default();
        if alternate != state {
            counts = resident.apply(&workload, alternate)?;
            state = alternate;
        }
        let report = resident.draw(&mut renderer, background)?;
        renderer.wait_for_last_draw(WAIT_TIMEOUT)?;
        let elapsed = u64::try_from(started.elapsed().as_nanos())?;
        if index < workload.warmup_frames {
            continue;
        }
        let stats = renderer
            .last_line_stats()
            .ok_or_else(|| error("missing resident draw counters"))?;
        let composite = report.composite;
        if composite.layers_drawn != 5
            || composite.layers_total != 5
            || composite.composite_draws != 5
            || composite.coverage.draws as u64 != report.planned_coverage_draws
            || composite.composite_passes != if report.merged_composite { 1 } else { 5 }
            || report.scene_clears != 1
            || report.scene_passes
                != composite.composite_passes + u32::from(!report.merged_composite)
            || report.skipped_zero_alpha != 0
            || report.skipped_empty_clip != 0
        {
            return Err(error(format!(
                "frame {index}: plan drew {} of 5 layers in {} passes (skipped alpha {}, skipped clip {})",
                composite.layers_drawn,
                composite.composite_passes,
                report.skipped_zero_alpha,
                report.skipped_empty_clip
            )));
        }
        if stats.buffer_creations != 0 {
            return Err(error(format!(
                "frame {index}: resident buffers were rebuilt {} time(s)",
                stats.buffer_creations
            )));
        }
        let alpha_workload = workload.id.ends_with("-alpha");
        if alpha_workload {
            if stats.curve_expansions != 0 || stats.point_upload_bytes != 0 {
                return Err(error(format!(
                    "frame {index}: an alpha-only update re-uploaded geometry (expansions {}, point bytes {})",
                    stats.curve_expansions, stats.point_upload_bytes
                )));
            }
        } else if stats.curve_expansions != 1 || stats.point_upload_bytes == 0 {
            return Err(error(format!(
                "frame {index}: the geometry update did not re-encode (expansions {}, point bytes {})",
                stats.curve_expansions, stats.point_upload_bytes
            )));
        }
        samples.push(elapsed);
        update_counts.push(json!({
            "data_updates": counts.data,
            "path_updates": counts.path,
            "alpha_updates": counts.alpha,
        }));
        work.push(json!({
            "scene_passes": report.scene_passes,
            "planned_coverage_draws": report.planned_coverage_draws,
            "coverage_passes": composite.coverage.passes,
            "coverage_draws": composite.coverage.draws,
            "layers_drawn": composite.layers_drawn,
            "lines_drawn": composite.lines_drawn,
            "dash_drawn": composite.dash_drawn,
            "curves_drawn": composite.curves_drawn,
            "uniform_slots_used": report.uniform_slots_used,
            "composite_draws": composite.composite_draws,
            "estimated_bytes": report.total_bytes_estimated(),
            "curve_expansions": stats.curve_expansions,
            "point_upload_bytes": stats.point_upload_bytes,
            "data_point_scans": stats.data_point_scans,
            "buffer_creations": stats.buffer_creations,
            "draw_calls": stats.draw_calls,
            "pixel_readback_bytes": 0,
            "readback_calls": 0,
        }));
    }
    if let Some(png) = verify_png {
        // Post-loop scene agreement check. It runs outside the timed region and
        // performs the only pixel copy in this program.
        let image = renderer.export_composite_scene()?;
        let bytes = util::encode_png(image.rgba, image.width, image.height)?;
        write_new(&png, &bytes)?;
    }
    let info = renderer.info();
    let peak_rss_bytes = peak_rss_bytes()?;
    let after = identity::snapshot(&input_path)?;
    let verified = if before.same_as(&after) {
        "unchanged"
    } else {
        "changed"
    };
    let record = json!({
        "schema_version": 1,
        "endpoint": ENDPOINT,
        "workload": workload.id,
        "mode": workload.mode,
        "input_sha256": input_sha256,
        "warmup_frames": workload.warmup_frames,
        "measured_frames": workload.measured_frames,
        "frame": {
            "width": workload.frame.width,
            "height": workload.frame.height,
            "dpi": workload.frame.dpi,
            "sample_count": workload.frame.sample_count,
        },
        "order": resident.order(),
        "change_mask": resident.change_mask(),
        "update_counts": update_counts,
        "samples_ns": samples,
        "work": work,
        "pixel_readback_bytes": 0,
        "readback_calls": 0,
        "peak_rss_bytes": peak_rss_bytes,
        "source_identity": {
            "kind": "content-tree/1",
            "before": before.json(),
            "after": after.json(),
            "verified": verified,
        },
        "executable_sha256": sha256(&fs::read(env::current_exe()?)?),
        "identity": {
            "adapter": info.adapter,
            "backend": info.backend,
            "device_type": info.device_type,
            "driver": info.driver,
            "format": info.format,
            "sample_count": info.sample_count,
            "release": true,
        },
    });
    let mut body = serde_json::to_vec_pretty(&record)?;
    body.push(b'\n');
    write_new(&output_path, &body)?;
    if verified == "changed" {
        return Err(error(
            "source, lockfile or workload changed during the run; this sample is not bound to one content identity",
        ));
    }
    Ok(())
}

fn validate(workload: &Workload) -> Result<()> {
    if workload.schema != SCHEMA
        || workload.endpoint != ENDPOINT
        || workload.mode != "update"
        || workload.warmup_frames == 0
        || workload.measured_frames < 20
        || workload.artists.len() != workload.artists_alt.len()
        || workload.artists.is_empty()
    {
        return Err(error("invalid composite timing workload"));
    }
    for (left, right) in workload.artists.iter().zip(&workload.artists_alt) {
        let same_clip = left.clip.map(|rect| (rect.x0, rect.y0, rect.x1, rect.y1))
            == right.clip.map(|rect| (rect.x0, rect.y0, rect.x1, rect.y1));
        if left.slot != right.slot
            || left.kind != right.kind
            || left.zorder != right.zorder
            || left.insertion_index != right.insertion_index
            || !same_clip
            || left.style.linewidth_pt != right.style.linewidth_pt
            || left.style.color != right.style.color
        {
            return Err(error(format!(
                "slot {}: the alternate state changes the artist identity, not its state",
                left.slot
            )));
        }
        if left.alpha.is_none() || right.alpha.is_none() {
            return Err(error("timing artists must declare an explicit alpha"));
        }
    }
    Ok(())
}

fn antialiasing(workload: &Workload) -> Result<Antialiasing> {
    match workload.frame.sample_count {
        1 => Ok(Antialiasing::None),
        4 => Ok(Antialiasing::Msaa4),
        other => Err(error(format!("unsupported sample count {other}"))),
    }
}

fn background(workload: &Workload) -> Result<Background> {
    let [r, g, b, _] = workload.frame.background_srgb8()?;
    Ok(Background {
        color: Srgba8 { r, g, b, a: 255 },
    })
}

/// Resident models plus the alternate state they are committed to.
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
    order: Vec<u32>,
}

impl Scene {
    fn new(workload: &Workload) -> Result<Self> {
        let view = LineView::from_ranges(
            [0.0, f64::from(workload.frame.width)],
            [0.0, f64::from(workload.frame.height)],
            [
                f64::from(workload.frame.width),
                f64::from(workload.frame.height),
            ],
            workload.frame.dpi,
        )?;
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
            let clip = match artist.clip {
                Some(rect) => Some(rect.to_clip_rect()?),
                None => None,
            };
            let id = LINE_ID_BASE + u64::from(artist.slot);
            let (kind, model, target) = match artist.kind.as_str() {
                "line" => {
                    if artist.points.len() < 2 {
                        return Err(error(format!(
                            "slot {}: a line needs at least two points",
                            artist.slot
                        )));
                    }
                    let line = Line2D::new(
                        LineId::new(id),
                        LineData::from_points(artist.points.clone()),
                        style,
                    )?;
                    let index = lines.len();
                    lines.push(line);
                    line_changed.push(alternate.points != artist.points);
                    line_data[0].push(artist.points.clone());
                    line_data[1].push(alternate.points.clone());
                    (Kind::Line, index, FrameTarget::Line(index_u32(index)?))
                }
                "path" => {
                    let path = Path2D::new(
                        PathId::new(id),
                        PathData::new(build_commands(artist)?)?,
                        style,
                    )?;
                    let index = paths.len();
                    paths.push(path);
                    path_changed.push(path_signature(alternate) != path_signature(artist));
                    path_data[0].push(PathData::new(build_commands(artist)?)?);
                    path_data[1].push(PathData::new(build_commands(alternate)?)?);
                    (Kind::Path, index, FrameTarget::Path(index_u32(index)?))
                }
                other => return Err(error(format!("unknown kind {other}"))),
            };
            let [r, g, b] = parse_rgb(&artist.style.color)?;
            entries.push(Entry {
                slot: artist.slot,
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
        let target = ClipTarget::new(workload.frame.width, workload.frame.height)?;
        let plan = plan_frame(target, lines.len(), paths.len(), &slots)?;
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
            return Err(error(format!(
                "resolved order {:?} differs from the declared order {expected:?}",
                plan.ordered_slots()
            )));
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
            order: expected,
        })
    }

    fn order(&self) -> Vec<u32> {
        self.order.clone()
    }

    /// Per-artist fields that differ between the two declared states.
    fn change_mask(&self) -> Vec<serde_json::Value> {
        self.entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let (data_changed, path_changed) = match entry.kind {
                    Kind::Line => (self.line_changed[entry.model], false),
                    Kind::Path => (false, self.path_changed[entry.model]),
                };
                json!({
                    "slot": entry.slot,
                    "kind": match entry.kind {
                        Kind::Line => "line",
                        Kind::Path => "path",
                    },
                    "data_changed": data_changed,
                    "path_changed": path_changed,
                    "alpha_changed": self.alpha_changed[index],
                })
            })
            .collect()
    }

    /// Commit the fields that changed for this frame. Called inside the timed region.
    fn apply(&mut self, workload: &Workload, alternate: bool) -> Result<UpdateCounts> {
        let source = if alternate {
            &workload.artists_alt
        } else {
            &workload.artists
        };
        let side = usize::from(alternate);
        let mut counts = UpdateCounts::default();
        for (index, artist) in source.iter().enumerate() {
            let entry = &self.entries[index];
            match entry.kind {
                Kind::Line if self.line_changed[entry.model] => {
                    let revision = self.lines[entry.model].revisions().commit;
                    self.lines[entry.model].commit(LineUpdate::new(revision).with_data(
                        LineData::from_points(self.line_data[side][entry.model].clone()),
                    ))?;
                    counts.data += 1;
                }
                Kind::Path if self.path_changed[entry.model] => {
                    let revision = self.paths[entry.model].revisions().commit;
                    self.paths[entry.model].commit(
                        PathUpdate::new(revision)
                            .with_data(self.path_data[side][entry.model].clone()),
                    )?;
                    counts.path += 1;
                }
                Kind::Line | Kind::Path => {}
            }
            if self.alpha_changed[index] {
                self.layers[index].alpha = artist.alpha;
                counts.alpha += 1;
            }
        }
        Ok(counts)
    }

    fn draw(
        &self,
        renderer: &mut OffscreenRenderer,
        background: Background,
    ) -> Result<FrameReport> {
        let lines: Vec<LineRenderRequest<'_>> = self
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
        let paths: Vec<CurveRenderRequest<'_>> = self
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
        Ok(renderer.draw_frame_composite(&lines, &paths, &self.slots, &self.layers, background)?)
    }
}

fn path_signature(artist: &Artist) -> Vec<(String, Vec<[f64; 2]>)> {
    artist
        .commands
        .iter()
        .map(|command| (command.code.clone(), command.points.clone()))
        .collect()
}

fn build_commands(artist: &Artist) -> Result<Vec<PathCommand>> {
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
            other => return Err(error(format!("unknown path command {other}"))),
        });
    }
    Ok(commands)
}

fn point(command: &Command, index: usize) -> Result<[f64; 2]> {
    command
        .points
        .get(index)
        .copied()
        .ok_or_else(|| error(format!("command {} is missing point {index}", command.code)))
}

fn index_u32(index: usize) -> Result<u32> {
    u32::try_from(index).map_err(|_| error("too many models for one frame"))
}

fn peak_rss_bytes() -> Result<u64> {
    let query = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
    let rss = ProcessCommand::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()?;
    if !rss.status.success() {
        return Err(error("peak RSS query failed"));
    }
    Ok(String::from_utf8(rss.stdout)?.trim().parse()?)
}
