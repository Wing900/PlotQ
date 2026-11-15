//! One product arm over one frozen scene.
//!
//! Every arm runs the same product entry, the same target size and the same
//! input sequence. Arms differ only in two renderer switches:
//!
//! | arm | `merge_points` | legacy uniform writes |
//! |-----|----------------|-----------------------|
//! | c0  | off            | kept                  |
//! | u1  | off            | dropped for instanced slots |
//! | u2  | on             | kept                  |
//! | u3  | on             | dropped for instanced slots |
//!
//! `c0` is the control: it is the historical product path with the arena and
//! the instanced fast path enabled, so every other arm is measured against the
//! same baseline.
//!
//! The endpoint is `total_ns`: model commits start to the end of the wait for
//! this frame's submission. Input generation, warmup, tracing, PNG writes and
//! pixel readback happen outside the measured region.

use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, LineRenderRequest, LineView};
use matplotlib_gx_core::render::{
    Antialiasing, DepthFrameReport, LineInstancing, OffscreenRenderer, RenderError, RendererConfig,
    RendererInfo, StorageStrategy,
};

use crate::metrics::{FrameCounters, FrameTiming};
use crate::workload::{self, Scene, Update};

/// How long the CPU blocks for one submission before the frame fails.
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// One measured route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arm {
    /// Arena and instancing on, merged points off, legacy uniform writes kept.
    C0,
    /// Merged points off, legacy uniform writes dropped for instanced slots.
    U1,
    /// Merged points on, legacy uniform writes kept.
    U2,
    /// Both mechanisms on.
    U3,
}

impl Arm {
    /// Parse one CLI value.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "c0" => Ok(Self::C0),
            "u1" => Ok(Self::U1),
            "u2" => Ok(Self::U2),
            "u3" => Ok(Self::U3),
            other => Err(format!("unknown arm `{other}`; expected c0, u1, u2 or u3")),
        }
    }

    /// Stable label for reports and file names.
    pub fn label(self) -> &'static str {
        match self {
            Self::C0 => "c0",
            Self::U1 => "u1",
            Self::U2 => "u2",
            Self::U3 => "u3",
        }
    }

    /// Every arm, in report order.
    pub fn all() -> [Self; 4] {
        [Self::C0, Self::U1, Self::U2, Self::U3]
    }

    /// Whether this arm asks the arena to merge point writes.
    pub fn merge_points(self) -> bool {
        matches!(self, Self::U2 | Self::U3)
    }

    /// Whether this arm drops per-artist uniform writes a batch replaces.
    pub fn skip_legacy(self) -> bool {
        matches!(self, Self::U1 | Self::U3)
    }

    /// What this arm changes, for the report.
    pub fn description(self) -> &'static str {
        match self {
            Self::C0 => "control: arena + instancing, one copy per line",
            Self::U1 => "drop per-artist uniform writes for instanced slots",
            Self::U2 => "merge arena point writes into legal spans",
            Self::U3 => "both U1 and U2",
        }
    }
}

/// One artist's two states.
pub(crate) struct Model {
    line: Line2D,
    base_style: LineStyle,
    alt_style: LineStyle,
    base_points: Vec<[f64; 2]>,
    alt_points: Vec<[f64; 2]>,
}

/// Why one frame did not produce a measurement.
pub enum FrameFailure {
    /// The route refuses this frame; record it as a support-range fact.
    Rejected(String),
    /// The route failed; stop the run.
    Failed(String),
}

/// Everything one arm produced for one scene.
pub struct ArmRun {
    pub timings: Vec<FrameTiming>,
    pub counters: Vec<FrameCounters>,
    pub info: RendererInfo,
    /// Warmed renderer and models, so capture draws on resident state.
    pub renderer: OffscreenRenderer,
    pub models: Vec<Model>,
}

/// Build every artist's model for one scene.
fn build_models(scene: &Scene) -> Result<Vec<Model>, String> {
    let mut models = Vec::with_capacity(scene.lines);
    for index in 0..scene.lines {
        let base_points = workload::short_points(index);
        let alt_points = workload::alt_points(&base_points, index);
        let base_style = LineStyle {
            color: workload::palette_color(index, scene.alpha()),
            width_points: workload::WIDTH_POINTS,
            visible: true,
        };
        let alt_style = LineStyle {
            color: workload::palette_color(index + 1, scene.alpha()),
            width_points: workload::WIDTH_POINTS * 1.5,
            visible: true,
        };
        let line = Line2D::new(
            LineId::new(index as u64),
            LineData::from_points(base_points.clone()),
            base_style,
        )
        .map_err(|error| format!("line {index}: {error:?}"))?;
        models.push(Model {
            line,
            base_style,
            alt_style,
            base_points,
            alt_points,
        });
    }
    Ok(models)
}

/// What one frame's model commits changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameChanges {
    /// Lines whose coordinates this frame replaced.
    pub data_changed: u64,
    /// Lines whose style this frame replaced.
    pub style_changed: u64,
}

/// Commit the selected state for every artist, skipping unchanged commits.
///
/// Each update class touches exactly one thing:
///
/// - `Dense` replaces every line's coordinates and no style.
/// - `Sparse` replaces the coordinates of every `stride`-th line and no style.
/// - `Style` replaces every line's style and no coordinates.
/// - `View` and `Static` commit nothing.
///
/// A style change is never used to make a data frame look different, so a
/// data measurement cannot be credited with uniform work it did not isolate.
fn set_frame(
    scene: &Scene,
    models: &mut [Model],
    alternate: bool,
) -> Result<FrameChanges, String> {
    let touches_data = matches!(scene.update, Update::Dense | Update::Sparse(_));
    let touches_style = scene.update == Update::Style;
    // A sparse frame replaces the points of every `stride`-th line, so the
    // frame produces scattered dirty windows instead of one contiguous run.
    // The rest keep their current points and commit nothing for data.
    let stride = match scene.update {
        Update::Sparse(every) => every.max(1),
        _ => 1,
    };
    let mut changes = FrameChanges::default();
    for (index, model) in models.iter_mut().enumerate() {
        let selected = (index as u64).is_multiple_of(stride);
        let points = if alternate {
            &model.alt_points
        } else {
            &model.base_points
        };
        let style = if alternate {
            model.alt_style
        } else {
            model.base_style
        };
        let points = if touches_data && selected {
            points
        } else {
            model.line.data().points()
        };
        let style = if touches_style { style } else { model.line.style() };
        let data_changed = model.line.data().points() != points;
        let style_changed = model.line.style() != style;
        if !data_changed && !style_changed {
            continue;
        }
        let mut update = LineUpdate::new(model.line.revisions().commit);
        if data_changed {
            update = update.with_data(LineData::from_points(points.to_vec()));
        }
        if style_changed {
            update = update.with_style(style);
        }
        model
            .line
            .commit(update)
            .map_err(|error| format!("commit: {error:?}"))?;
        changes.data_changed += u64::from(data_changed);
        changes.style_changed += u64::from(style_changed);
    }
    Ok(changes)
}

/// Painter order: ascending zorder, then insertion index, then model index.
fn painter_order(models: &[Model]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..models.len()).collect();
    order.sort_by(|&left, &right| {
        workload::zorder(left)
            .partial_cmp(&workload::zorder(right))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.cmp(&right))
    });
    order
}

fn build_requests<'a>(models: &'a [Model], view: LineView) -> Vec<LineRenderRequest<'a>> {
    models
        .iter()
        .map(|model| LineRenderRequest {
            line: &model.line,
            view,
            appearance: LineAppearance {
                cap: workload::CAP,
                ..LineAppearance::default()
            },
            dash: None,
        })
        .collect()
}

fn build_slots(order: &[usize]) -> Vec<FrameSlot> {
    order
        .iter()
        .enumerate()
        .map(|(slot, &index)| FrameSlot {
            slot: slot as u32,
            target: FrameTarget::Line(index as u32),
            zorder: workload::zorder(index),
            insertion_index: index as u64,
            clip: None,
        })
        .collect()
}

fn map_error(error: RenderError) -> FrameFailure {
    match error {
        RenderError::DepthUnsupported(reason) => FrameFailure::Rejected(reason.to_string()),
        RenderError::UnsupportedTransparency => {
            FrameFailure::Rejected("unsupported transparency".to_string())
        }
        other => FrameFailure::Failed(format!("draw: {other:?}")),
    }
}

/// Commit one state and draw it without measuring.
///
/// The capture path uses this so the three state images come from the same
/// warmed renderer the timed frames used.
pub fn draw_state(
    scene: &Scene,
    models: &mut [Model],
    renderer: &mut OffscreenRenderer,
    alternate: bool,
) -> Result<(), String> {
    run_frame(scene, models, renderer, alternate)
        .map(|_| ())
        .map_err(|failure| match failure {
            FrameFailure::Rejected(reason) => format!("capture: rejected: {reason}"),
            FrameFailure::Failed(error) => format!("capture: {error}"),
        })
}

/// Run one frame and return its timing and counters.
///
/// `trace` is left to the caller: this function never enables tracing, because
/// cloning payloads must stay outside the measured region.
pub fn run_frame(
    scene: &Scene,
    models: &mut [Model],
    renderer: &mut OffscreenRenderer,
    alternate: bool,
) -> Result<(FrameTiming, FrameCounters), FrameFailure> {
    let started = Instant::now();

    let update_started = Instant::now();
    let changes = set_frame(scene, models, alternate).map_err(FrameFailure::Failed)?;
    let update_ns = nanos(update_started.elapsed());

    let (x, y) = scene.view_ranges(alternate);
    let view = LineView::from_ranges(x, y, scene.viewport(), workload::DPI)
        .map_err(|error| FrameFailure::Failed(format!("view: {error:?}")))?;
    let requests = build_requests(models, view);
    let order = painter_order(models);
    let slots = build_slots(&order);

    // `draw_frame_depth` prepares, encodes and submits in one call, so the
    // prepare stage is recovered from the CPU stages it reports: the pack
    // duration is the prepare call itself, and the submit duration is the
    // `Queue::submit` call. Everything else in the draw is encoding.
    let draw_started = Instant::now();
    let report = renderer
        .draw_frame_depth(&requests, &[], &slots)
        .map_err(map_error)?;
    let draw_ns = nanos(draw_started.elapsed());

    let wait_started = Instant::now();
    renderer
        .wait_for_last_draw(WAIT_TIMEOUT)
        .map_err(|error| FrameFailure::Failed(format!("wait: {error:?}")))?;
    let wait_ns = nanos(wait_started.elapsed());

    let total_ns = nanos(started.elapsed());
    let cpu = renderer.last_draw_cpu().unwrap_or_default();
    let pack_ns = nanos(cpu.pack);
    let submit_ns = nanos(cpu.submit);
    let encode_ns = draw_ns.saturating_sub(pack_ns).saturating_sub(submit_ns);

    let mut counters = counters_for(renderer, &report);
    counters.data_changed = changes.data_changed;
    counters.style_changed = changes.style_changed;
    // `pack` covers the whole prepare call, so it is the prepare stage. It is
    // also part of the draw window, so `encode_ns` excludes it to keep the
    // stages disjoint and their sum equal to `total_ns`.
    Ok((
        FrameTiming {
            update_ns,
            prepare_ns: pack_ns,
            pack_ns,
            encode_ns,
            submit_ns,
            wait_ns,
            total_ns,
        },
        counters,
    ))
}

/// Collect this frame's counters from the plan and the depth report.
///
/// The depth route clears the ordinary frame stats, so the prepare counters
/// come from , which the route stamps with the plan's own
/// stats. The report carries the encoded and attachment counts.
fn counters_for(renderer: &OffscreenRenderer, report: &DepthFrameReport) -> FrameCounters {
    let mut counters = FrameCounters {
        passes: u64::from(report.color_passes),
        resolves: u64::from(report.resolves),
        submits: u64::from(report.submits),
        draws: report.line_draws,
        instanced_slots: report.instanced_instances,
        legacy_slots: report.legacy_line_draws,
        descriptor_upload_bytes: report.instanced_upload_bytes,
        buffer_creations: u64::from(report.buffer_creations),
        reserved_bytes: report.target_bytes,
        ..FrameCounters::default()
    };
    if let Some(stats) = renderer.last_line_stats() {
        counters.copies = stats.copy_commands;
        counters.writes = stats.upload_calls;
        counters.point_upload_bytes = stats.point_upload_bytes;
        counters.run_id_upload_bytes = stats.run_id_upload_bytes;
        counters.uniform_upload_bytes = stats.uniform_upload_bytes;
        counters.merged_point_spans = stats.merged_point_spans;
        counters.unowned_gap_bytes = stats.merged_point_gap_bytes;
        counters.requested_bytes = stats.requested_bytes;
        counters.uploaded_bytes = stats.uploaded_bytes;
        counters.skipped_bytes = stats.skipped_bytes;
        counters.copied_bytes = stats.uploaded_bytes;
    }
    if let Some(arena) = renderer.arena_stats() {
        counters.arena_point_capacity = arena.point_capacity;
        counters.arena_growths = u64::from(arena.growths);
    }
    counters
}

/// Run one arm over one scene.
///
/// Warmup frames are not recorded. A rejected frame ends the run with the
/// reason; a failed frame returns the error.
pub fn run_arm(scene: &Scene, arm: Arm, warmup: usize, frames: usize) -> Result<ArmRun, String> {
    let config = RendererConfig {
        width: workload::WIDTH,
        height: workload::HEIGHT,
        background_srgb8: workload::BACKGROUND,
        antialiasing: Antialiasing::Msaa4,
        storage: StorageStrategy::SharedArena,
        instancing: LineInstancing::On,
        ..RendererConfig::default()
    };
    let mut renderer =
        OffscreenRenderer::new(config).map_err(|error| format!("renderer: {error:?}"))?;
    renderer.set_merge_points(arm.merge_points());
    renderer.set_skip_legacy_uniforms(arm.skip_legacy());
    let info = renderer.info().clone();

    let mut models = build_models(scene)?;
    let mut timings = Vec::with_capacity(frames);
    let mut counters = Vec::with_capacity(frames);

    for frame in 0..(warmup + frames) {
        let alternate = frame % 2 == 1;
        match run_frame(scene, &mut models, &mut renderer, alternate) {
            Ok((timing, frame_counters)) => {
                if frame >= warmup {
                    timings.push(timing);
                    counters.push(frame_counters);
                }
            }
            Err(FrameFailure::Rejected(reason)) => {
                return Err(format!("rejected: {reason}"));
            }
            Err(FrameFailure::Failed(error)) => return Err(error),
        }
    }

    Ok(ArmRun {
        timings,
        counters,
        info,
        renderer,
        models,
    })
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}
