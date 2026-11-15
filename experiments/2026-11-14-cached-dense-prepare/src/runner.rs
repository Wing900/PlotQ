//! One arm over one frozen scene.
//!
//! Every arm runs the same product entry, the same target size and the same
//! input sequence. The measured window is:
//!
//! ```text
//! update -> prepare -> encode -> submit -> wait
//! ```
//!
//! `prepare_ns` is the product prepare call. The split comes from the plan's
//! own observation-only probe, so it divides that same call instead of moving
//! a boundary. `wait_ns` is a CPU block, never GPU execution time.

use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, LineRenderRequest, LineView};
use matplotlib_gx_core::render::{
    Antialiasing, DepthFrameReport, LineInstancing, OffscreenRenderer, RendererConfig,
    RendererInfo, StorageStrategy,
};

use crate::arms::Arm;
use crate::metrics::{FrameCounters, FrameTiming, PrepareSplit};
use crate::workload::{self, Scene, Update};

/// How long the CPU blocks for one submission before the frame fails.
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// One artist's two states.
pub(crate) struct Model {
    line: Line2D,
    base_style: LineStyle,
    alt_style: LineStyle,
    base_points: Vec<[f64; 2]>,
    alt_points: Vec<[f64; 2]>,
}

/// What one frame's model commits changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameChanges {
    /// Lines whose coordinates this frame replaced.
    pub data_changed: u64,
    /// Lines whose style this frame replaced.
    pub style_changed: u64,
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
    pub splits: Vec<PrepareSplit>,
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

/// Commit the selected state for every artist, skipping unchanged commits.
///
/// Each update class touches exactly one thing:
///
/// - `Dense` replaces every line's coordinates and no style.
/// - `Sparse` replaces the coordinates of every `stride`-th line and no style.
/// - `Style` replaces every line's style and no coordinates.
/// - `Static` commits nothing.
fn set_frame(
    scene: &Scene,
    models: &mut [Model],
    alternate: bool,
) -> Result<FrameChanges, String> {
    let touches_data = matches!(scene.update, Update::Dense | Update::Sparse(_));
    let touches_style = scene.update == Update::Style;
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

/// Painter order: ascending zorder, then model index.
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
                join: workload::JOIN,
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
        .map(|(draw_index, &model_index)| FrameSlot {
            slot: model_index as u32,
            target: FrameTarget::Line(model_index as u32),
            zorder: workload::zorder(model_index),
            insertion_index: draw_index as u64,
            clip: None,
        })
        .collect()
}

/// Commit one state and draw it without measuring.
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

/// Run one frame and return its timing, split and counters.
pub fn run_frame(
    scene: &Scene,
    models: &mut [Model],
    renderer: &mut OffscreenRenderer,
    alternate: bool,
) -> Result<(FrameTiming, PrepareSplit, FrameCounters), FrameFailure> {
    let started = Instant::now();

    let update_started = Instant::now();
    let changes = set_frame(scene, models, alternate).map_err(FrameFailure::Failed)?;
    let update_ns = nanos(update_started.elapsed());

    let (x, y) = scene.view_ranges();
    let view = LineView::from_ranges(x, y, scene.viewport(), workload::DPI)
        .map_err(|error| FrameFailure::Failed(format!("view: {error:?}")))?;
    let requests = build_requests(models, view);
    let order = painter_order(models);
    let slots = build_slots(&order);

    // `draw_frame_depth` prepares, encodes and submits in one call, so the
    // prepare stage is recovered from the CPU stages it reports: the pack
    // duration is the prepare call itself, and the submit duration is the
    // `Queue::submit` call. Everything else in the draw is encoding.
    let lookups_before = renderer.line_lookups();
    let allocations_before = crate::alloc::allocations();
    let allocated_bytes_before = crate::alloc::allocated_bytes();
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
    let prepare_ns = nanos(cpu.pack);
    let submit_ns = nanos(cpu.submit);
    let encode_ns = draw_ns.saturating_sub(prepare_ns).saturating_sub(submit_ns);
    let split = prepare_split(renderer);

    let mut counters = counters_for(renderer, &report);
    counters.line_lookups = renderer.line_lookups().saturating_sub(lookups_before);
    counters.frame_allocations = crate::alloc::allocations().saturating_sub(allocations_before);
    counters.frame_allocated_bytes =
        crate::alloc::allocated_bytes().saturating_sub(allocated_bytes_before);
    counters.data_changed = changes.data_changed;
    counters.style_changed = changes.style_changed;
    Ok((
        FrameTiming {
            update_ns,
            prepare_ns,
            encode_ns,
            submit_ns,
            wait_ns,
            total_ns,
        },
        split,
        counters,
    ))
}

/// Read the plan's observation-only prepare split.
fn prepare_split(renderer: &OffscreenRenderer) -> PrepareSplit {
    let Some(probe) = renderer.last_line_probe() else {
        return PrepareSplit::default();
    };
    PrepareSplit {
        validate_ns: nanos(probe.validate),
        reserve_ns: nanos(probe.reserve),
        geometry_ns: nanos(probe.geometry),
        geometry_scan_ns: nanos(probe.geometry_scan),
        geometry_bookkeeping_ns: nanos(probe.geometry_bookkeeping),

        instances_ns: nanos(probe.instances),
        legacy_ns: nanos(probe.legacy),
        upload_ns: nanos(probe.upload),
        finish_ns: nanos(probe.finish),
    }
}

/// Collect this frame's counters from the plan and the depth report.
fn counters_for(renderer: &OffscreenRenderer, report: &DepthFrameReport) -> FrameCounters {
    let mut counters = FrameCounters {
        draws: report.line_draws,
        instanced_slots: report.instanced_instances,
        legacy_slots: report.legacy_line_draws,
        descriptor_upload_bytes: report.instanced_upload_bytes,
        buffer_creations: u64::from(report.buffer_creations),
        ..FrameCounters::default()
    };
    if let Some(stats) = renderer.last_line_stats() {
        counters.copies = stats.copy_commands;
        counters.writes = stats.upload_calls;
        counters.point_upload_bytes = stats.point_upload_bytes;
        counters.run_id_upload_bytes = stats.run_id_upload_bytes;
        counters.uniform_upload_bytes = stats.uniform_upload_bytes;
        counters.merged_point_spans = stats.merged_point_spans;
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
    if !arm.is_implemented() {
        return Err(format!(
            "arm `{}` is not implemented in the product path yet",
            arm.label()
        ));
    }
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
    renderer.set_fuse_batch(arm.fuse_batch());
    let info = renderer.info().clone();

    let mut models = build_models(scene)?;
    let mut timings = Vec::with_capacity(frames);
    let mut splits = Vec::with_capacity(frames);
    let mut counters = Vec::with_capacity(frames);

    for frame in 0..(warmup + frames) {
        let alternate = frame % 2 == 1;
        match run_frame(scene, &mut models, &mut renderer, alternate) {
            Ok((timing, split, frame_counters)) => {
                if frame >= warmup {
                    timings.push(timing);
                    splits.push(split);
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
        splits,
        counters,
        info,
        renderer,
        models,
    })
}

fn map_error(error: matplotlib_gx_core::render::RenderError) -> FrameFailure {
    match error {
        matplotlib_gx_core::render::RenderError::DepthUnsupported(reason) => {
            FrameFailure::Rejected(format!("{reason:?}"))
        }
        other => FrameFailure::Failed(format!("{other:?}")),
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painter_order_is_stable_for_equal_zorders() {
        let models = build_models(&Scene::new(7, Update::Dense, true))
            .expect("models for seven lines");
        let order = painter_order(&models);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..7).collect::<Vec<usize>>());
        let mut zorders: Vec<f64> = order.iter().map(|&index| workload::zorder(index)).collect();
        let before = zorders.clone();
        zorders.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
        assert_eq!(zorders, before);
    }
}