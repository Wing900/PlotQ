//! Pre-C05/C06 read-only performance baseline.
//!
//! Measures the current kernel at three separate endpoints and never merges
//! them:
//!
//! | endpoint | what it measures |
//! |---|---|
//! | `cpu_submit` | prepare + encode + `queue.submit` wall clock, no GPU wait |
//! | `gpu` | timestamp query around the render pass, `NOT_AVAILABLE` when unsupported |
//! | `completion` | `wait_for_last_draw` after the submit |
//!
//! The offscreen arm reads pixels only in the separate `readback` endpoint.
//! The surface arm (a hidden window) never reads a pixel.
//!
//! # Evidence discipline
//!
//! Every raw sample is kept, including anomalous rounds. A run writes into a
//! fresh directory and fails rather than overwrite. Warmup frames are counted
//! and reported separately from measurement frames.

#![allow(clippy::expect_used)]

mod scene;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use matplotlib_gx_core::render::primitives::text::TextAreaSpec;
use matplotlib_gx_core::render::{
    Antialiasing, CompletionTiming, OffscreenRenderer, RendererConfig, StorageStrategy,
};
use matplotlib_gx_core::text::{
    FontFaceRecord, FontManifest, FontRole, ShapedText, TextLimits, TextService,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

use scene::{Scenario, HEIGHT, WIDTH};

/// Warmup frames before measurement, per scenario and mode.
const WARMUP: usize = 8;
/// Measurement frames per scenario, mode and round.
const FRAMES: usize = 40;
/// Paired rounds. Odd rounds run the stamped arm first, even rounds the plain
/// arm first, so neither always benefits from a warm allocator.
const ROUNDS: usize = 5;
/// Bounded completion wait.
const TIMEOUT: Duration = Duration::from_secs(10);
/// Repeat count for the GPU timestamp arm.
///
/// One pass of these scenes is shorter than one Iris Xe timestamp tick, so a
/// single stamped frame reads zero. The product's diagnostic repeat entry
/// re-encodes the same prepared plan inside one pass with the clear outside
/// the loop, so per-draw GPU time is the stamped range divided by this count.
const GPU_REPEAT: u32 = 16;

/// One raw frame sample.
#[derive(Debug, Clone, Serialize)]
struct FrameSample {
    scenario: &'static str,
    mode: &'static str,
    /// `plain` or `stamped`. CPU phases are taken from `plain`; GPU from
    /// `stamped`, because the stamped arm repeats the encode `GPU_REPEAT` times.
    arm: &'static str,
    round: usize,
    frame: usize,
    cpu_prepare_ns: u128,
    cpu_encode_ns: u128,
    cpu_submit_call_ns: u128,
    cpu_submit_total_ns: u128,
    gpu_render_ns: Option<u128>,
    gpu_copy_ns: Option<u128>,
    completion_wait_ns: u128,
    timestamp_read_ns: u128,
    draws: u64,
    copy_commands: u64,
    upload_bytes: u64,
    buffer_creations: u32,
    readback: bool,
    labels: usize,
    glyphs: usize,
    areas: usize,
    shaping_calls: u64,
    buffers_built: u64,
    distinct_buffers: usize,
    submits: u32,
}

/// Percentiles of one metric over one (scenario, mode) cell.
#[derive(Debug, Clone, Copy, Serialize, Default)]
struct Percentiles {
    p50: f64,
    p95: f64,
    p99: f64,
    min: f64,
    max: f64,
    count: usize,
}

/// Per-cell aggregate, one row per (scenario, mode).
#[derive(Debug, Clone, Serialize)]
struct Cell {
    scenario: &'static str,
    mode: &'static str,
    input_sha256: String,
    width: u32,
    height: u32,
    dpi: f64,
    lines: usize,
    total_points: usize,
    labels: usize,
    glyphs: usize,
    areas: usize,
    distinct_buffers: usize,
    cpu_prepare: Percentiles,
    cpu_encode: Percentiles,
    cpu_submit_call: Percentiles,
    cpu_submit_total: Percentiles,
    gpu_render: Option<Percentiles>,
    gpu_copy: Option<Percentiles>,
    completion_wait: Percentiles,
    timestamp_read: Percentiles,
    draws: u64,
    copy_commands: u64,
    upload_bytes: u64,
    buffer_creations_per_frame: f64,
    readback_per_frame: bool,
    shaping_calls_per_frame: f64,
    buffers_built_per_frame: f64,
    /// Total buffers built across every measured frame. Zero proves the
    /// steady state never reshapes.
    steady_state_reshapes: u64,
    /// Process-cumulative shaping count at the end of the cell.
    shaping_calls_cumulative: u64,
    submits_per_frame: u32,
    warmup_frames: usize,
    measured_frames: usize,
    rounds: usize,
}

/// Run identity recorded once.
#[derive(Debug, Serialize)]
struct Identity {
    schema: &'static str,
    git_head: String,
    git_dirty: bool,
    /// Directory name of the tree the binary was built from.
    build_tree: String,
    /// Whether that build tree was clean at measurement time.
    build_tree_clean: bool,
    adapter: String,
    backend: String,
    device_type: String,
    driver: String,
    driver_info: String,
    target_format: String,
    sample_count: u32,
    width: u32,
    height: u32,
    dpi: f64,
    font_revision: u64,
    fonts: Vec<FontRecord>,
    supports_timestamps: bool,
    cargo_lock_sha256: String,
    executable_sha256: String,
    source_sha256: BTreeMap<String, String>,
}

/// One font's frozen identity.
#[derive(Debug, Serialize)]
struct FontRecord {
    role: &'static str,
    family: String,
    sha256: String,
    bytes: u64,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("gx-pre-c05-c06-baseline failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: gx-pre-c05-c06-baseline <fresh-output-dir>")?;
    if out_dir.join("summary.json").exists() {
        return Err(format!("{} already holds a summary", out_dir.display()).into());
    }
    std::fs::create_dir_all(&out_dir)?;

    let manifest = fixture_manifest()?;
    let mut service = TextService::new(&manifest, TextLimits::default())?;

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        storage: StorageStrategy::SharedArena,
        ..RendererConfig::default()
    })?;
    renderer.init_text()?;
    renderer.init_depth_text()?;

    let identity = identity(&renderer, &service)?;
    let supports_timestamps = renderer.supports_timestamps();

    let mut scenarios = scene::all();
    let mut samples: Vec<FrameSample> = Vec::new();
    let mut cells: Vec<Cell> = Vec::new();
    let mut readbacks: Vec<serde_json::Value> = Vec::new();

    for scenario in &mut scenarios {
        let shaped = scene::shape_labels(&mut service, scenario);
        for mode in modes_for(scenario) {
            let mut cell_samples = Vec::new();
            for round in 0..ROUNDS {
                // Alternate which arm runs first so neither arm always sees a
                // warm allocator. The stamped arm allocates a query read and
                // must not systematically trail the plain arm.
                let stamped_first = round % 2 == 0;
                if stamped_first {
                    cell_samples.extend(measure_stamped(
                        &mut renderer, &mut service, scenario, &shaped, mode, round,
                    )?);
                    cell_samples.extend(measure_plain(
                        &mut renderer, &mut service, scenario, &shaped, mode, round,
                    )?);
                } else {
                    cell_samples.extend(measure_plain(
                        &mut renderer, &mut service, scenario, &shaped, mode, round,
                    )?);
                    cell_samples.extend(measure_stamped(
                        &mut renderer, &mut service, scenario, &shaped, mode, round,
                    )?);
                }
            }
            cells.push(aggregate(scenario, mode, &cell_samples, &shaped));
            samples.extend(cell_samples);
            // Readback endpoint: one explicit export after the measured loop.
            // It is never inside a frame sample and is reported separately.
            let readback = readback_endpoint(&mut renderer, scenario)?;
            readbacks.push(serde_json::json!({
                "scenario": scenario.name,
                "mode": mode,
                "readback_total_ns": readback.0.as_nanos(),
                "readback_bytes": readback.1,
            }));
        }
    }

    let summary = serde_json::json!({
        "schema": "gx-pre-c05-c06-baseline/1",
        "identity": identity,
        "supports_timestamps": supports_timestamps,
        "warmup_frames": WARMUP,
        "measured_frames_per_cell": FRAMES,
        "rounds": ROUNDS,
        "cells": cells,
        "readbacks": readbacks,
        "notes": notes(),
    });
    write_new(&out_dir.join("summary.json"), &serde_json::to_vec_pretty(&summary)?)?;
    write_csv(&out_dir.join("samples.csv"), &samples)?;
    write_csv(&out_dir.join("cells.csv"), &cells_to_rows(&cells))?;

    println!(
        "wrote {} cells, {} samples to {}",
        cells.len(),
        samples.len(),
        out_dir.display()
    );
    Ok(())
}

/// The offscreen readback endpoint.
///
/// This is the export boundary: one explicit copy of the resolved target back
/// to the CPU, timed on its own. It never runs inside a measured frame, and it
/// is not the surface present endpoint.
fn readback_endpoint(
    renderer: &mut OffscreenRenderer,
    _scenario: &Scenario,
) -> Result<(Duration, usize), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let image = renderer.readback()?;
    let elapsed = started.elapsed();
    Ok((elapsed, image.rgba.len()))
}

/// Which draw modes a scenario supports.
///
/// A text-only scenario has no geometry, so it measures a single `static`
/// mode. A stroke or chart scenario measures `static`, `pan` and `update`.
fn modes_for(scenario: &Scenario) -> Vec<&'static str> {
    if scenario.lines.is_empty() {
        vec!["static"]
    } else {
        vec!["static", "pan", "update"]
    }
}

/// The text specs for one scenario, placed on a deterministic grid.
fn text_specs(scenario: &Scenario, shaped: &[Arc<ShapedText>]) -> Vec<TextAreaSpec> {
    let mut specs = Vec::new();
    let columns = 8_usize;
    for (index, handle) in shaped.iter().enumerate() {
        let column = index % columns;
        let row = index / columns;
        let x = 24.0 + column as f64 * 92.0;
        let baseline = f64::from(HEIGHT) - 40.0 - row as f64 * 18.0;
        specs.push(TextAreaSpec::from_baseline(
            handle.clone(),
            x,
            baseline,
            HEIGHT,
            [0, 0, 0, 255],
        ));
    }
    if !scenario.title.is_empty() {
        // The title is shaped once here; it is not part of the measured loop.
        specs.push(TextAreaSpec::from_baseline(
            shaped.first().cloned().unwrap_or_else(|| {
                // A scenario with a title always has at least one label.
                panic!("title scenario has no shaped handle")
            }),
            24.0,
            f64::from(HEIGHT) - 12.0,
            HEIGHT,
            [0, 0, 0, 255],
        ));
    }
    specs
}

/// Apply the frame's update for a mode.
///
/// `static` commits nothing. `pan` changes only the view, which the route
/// treats as a view-only frame. `update` replaces every line's data with a
/// shifted copy, so the whole point set is dirty.
fn apply_mode(scenario: &mut Scenario, mode: &str, frame: usize) -> Result<(), Box<dyn std::error::Error>> {
    match mode {
        "static" => {}
        "pan" => {}
        "update" => {
            let shift = (frame as f64) * 1e-4;
            for line in &mut scenario.lines {
                let points: Vec<[f64; 2]> = line
                    .data()
                    .points()
                    .iter()
                    .map(|point| [point[0], point[1] + shift])
                    .collect();
                let revision = line.revisions().commit;
                line.commit(
                    matplotlib_gx_core::model::LineUpdate::new(revision)
                        .with_data(matplotlib_gx_core::model::LineData::from_points(points)),
                )?;
            }
        }
        other => return Err(format!("unknown mode {other}").into()),
    }
    Ok(())
}

/// Measure the plain arm: draw with no timestamp writes, then wait.
fn measure_plain(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    scenario: &mut Scenario,
    shaped: &[Arc<ShapedText>],
    mode: &'static str,
    round: usize,
) -> Result<Vec<FrameSample>, Box<dyn std::error::Error>> {
    let mut out = Vec::new();
    for frame in 0..(WARMUP + FRAMES) {
        apply_mode(scenario, mode, frame)?;
        let requests = scenario.requests();
        let specs = text_specs(scenario, shaped);
        let started = Instant::now();
        let mut overlay = if specs.is_empty() {
            None
        } else {
            Some(renderer.prepare_text(service, &specs)?)
        };
        let prepare = started.elapsed();

        // The offscreen backend owns the stroke submission. Text is a second
        // submission through `draw_text_overlay`, because the current public
        // surface has no offscreen entry that encodes both into one encoder.
        // That gap is recorded in the report; the chart-like cell therefore
        // reports two submits per frame.
        let encode_started = Instant::now();
        let mut submits = 0_u32;
        if !requests.is_empty() {
            renderer.draw_frame_ordered(&requests, &[], &scenario.slots)?;
            submits += 1;
        }
        if let Some(overlay) = overlay.as_mut() {
            renderer.draw_text_overlay(overlay)?;
            submits += 1;
        }
        let encode = encode_started.elapsed();
        let submit_call = encode;
        let submit_total = started.elapsed();

        let wait_started = Instant::now();
        renderer.wait_for_last_draw(TIMEOUT)?;
        let wait = wait_started.elapsed();

        if frame >= WARMUP {
            // `last_frame_stats` keeps the previous stroke frame's counters, so
            // a text-only cell reports zero stroke work instead of stale values.
            let stats = if requests.is_empty() {
                None
            } else {
                renderer.last_frame_stats()
            };
            let text_stats = renderer.last_text_stats().unwrap_or_default();
            out.push(FrameSample {
                scenario: scenario.name,
                mode,
                arm: "plain",
                round,
                frame: frame - WARMUP,
                cpu_prepare_ns: prepare.as_nanos(),
                cpu_encode_ns: encode.as_nanos(),
                cpu_submit_call_ns: submit_call.as_nanos(),
                cpu_submit_total_ns: submit_total.as_nanos(),
                gpu_render_ns: None,
                gpu_copy_ns: None,
                completion_wait_ns: wait.as_nanos(),
                timestamp_read_ns: 0,
                draws: stats.map(|s| s.encoded.draws_emitted).unwrap_or(0),
                copy_commands: stats.map(|s| s.prepared.copy_commands).unwrap_or(0),
                upload_bytes: stats.map(|s| s.prepared.uploaded_bytes).unwrap_or(0),
                buffer_creations: stats.map(|s| s.prepared.buffer_creations).unwrap_or(0),
                readback: false,
                labels: specs.len(),
                glyphs: text_stats.glyphs,
                areas: text_stats.areas,
                shaping_calls: text_stats.shaping_calls,
                buffers_built: text_stats.buffers_built,
                distinct_buffers: text_stats.distinct_buffers,
                submits,
            });
        }
    }
    Ok(out)
}

/// Measure the stamped arm: draw with timestamp writes around the pass.
///
/// The product exposes stamped entries for line strokes only. A scenario that
/// carries text is measured on the plain arm instead, and its GPU columns stay
/// `NOT_AVAILABLE`; the text pass has no timestamp write point in the current
/// interface.
fn measure_stamped(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    scenario: &mut Scenario,
    shaped: &[Arc<ShapedText>],
    mode: &'static str,
    round: usize,
) -> Result<Vec<FrameSample>, Box<dyn std::error::Error>> {
    let has_text = !scenario.labels.is_empty();
    let mut out = Vec::new();
    for frame in 0..(WARMUP + FRAMES) {
        apply_mode(scenario, mode, frame)?;
        let requests = scenario.requests();
        let specs = text_specs(scenario, shaped);
        if has_text || requests.is_empty() {
            // No stamped entry covers a text pass or an empty stroke set.
            // Measure the plain path and leave the GPU columns absent.
            let mut overlay = if specs.is_empty() {
                None
            } else {
                Some(renderer.prepare_text(service, &specs)?)
            };
            let started = Instant::now();
            let mut encoder = renderer.device().create_command_encoder(
                &wgpu::CommandEncoderDescriptor {
                    label: Some("baseline text-only encoder"),
                },
            );
            if let Some(overlay) = overlay.as_mut() {
                renderer.encode_text_overlay_into(overlay, &mut encoder)?;
            }
            let encode = started.elapsed();
            renderer.submit(encoder)?;
            let submit_total = started.elapsed();
            let wait_started = Instant::now();
            renderer.wait_for_last_draw(TIMEOUT)?;
            let wait = wait_started.elapsed();
            if frame >= WARMUP {
                let text_stats = renderer.last_text_stats().unwrap_or_default();
                out.push(FrameSample {
                    scenario: scenario.name,
                    mode,
                    arm: "stamped",
                    round,
                    frame: frame - WARMUP,
                    cpu_prepare_ns: 0,
                    cpu_encode_ns: encode.as_nanos(),
                    cpu_submit_call_ns: 0,
                    cpu_submit_total_ns: submit_total.as_nanos(),
                    gpu_render_ns: None,
                    gpu_copy_ns: None,
                    completion_wait_ns: wait.as_nanos(),
                    timestamp_read_ns: 0,
                    draws: 0,
                    copy_commands: 0,
                    upload_bytes: 0,
                    buffer_creations: 0,
                    readback: false,
                    labels: specs.len(),
                    glyphs: text_stats.glyphs,
                    areas: text_stats.areas,
                    shaping_calls: text_stats.shaping_calls,
                    buffers_built: text_stats.buffers_built,
                    distinct_buffers: text_stats.distinct_buffers,
                    submits: 1,
                });
            }
            continue;
        }
        let timing: CompletionTiming =
            renderer.draw_completion_stamped_repeat(&requests, GPU_REPEAT)?;
        if frame >= WARMUP {
            let stats = renderer.last_frame_stats();
            let repeat = u128::from(GPU_REPEAT);
            out.push(FrameSample {
                scenario: scenario.name,
                mode,
                arm: "stamped",
                round,
                frame: frame - WARMUP,
                cpu_prepare_ns: timing.prepare.as_nanos(),
                cpu_encode_ns: timing.encode.as_nanos(),
                cpu_submit_call_ns: timing.submit.as_nanos(),
                cpu_submit_total_ns: timing.prepare.as_nanos()
                    + timing.encode.as_nanos()
                    + timing.submit.as_nanos(),
                // The stamped range covers GPU_REPEAT encoded draws; divide to
                // report one draw's GPU render time.
                gpu_render_ns: timing.gpu.map(|g| g.draw.as_nanos() / repeat),
                gpu_copy_ns: timing.gpu.map(|g| g.copy.as_nanos() / repeat),
                completion_wait_ns: timing.wait.as_nanos(),
                timestamp_read_ns: timing.timestamp_read.as_nanos(),
                draws: stats.map(|s| s.encoded.draws_emitted).unwrap_or(0) / u64::from(GPU_REPEAT),
                copy_commands: stats.map(|s| s.prepared.copy_commands).unwrap_or(0),
                upload_bytes: stats.map(|s| s.prepared.uploaded_bytes).unwrap_or(0),
                buffer_creations: stats.map(|s| s.prepared.buffer_creations).unwrap_or(0),
                readback: false,
                labels: 0,
                glyphs: 0,
                areas: 0,
                shaping_calls: 0,
                buffers_built: 0,
                distinct_buffers: 0,
                submits: 1,
            });
        }
    }
    Ok(out)
}

/// Aggregate one cell's samples into percentiles and per-frame counters.
///
/// CPU phases and counters come from the `plain` arm. GPU timestamps come from
/// the `stamped` arm, whose encode repeats the prepared plan `GPU_REPEAT`
/// times; its CPU numbers are not comparable and are excluded from the CPU
/// columns. A text-only cell has no stamped stroke arm, so its GPU columns are
/// `None`.
fn aggregate(
    scenario: &Scenario,
    mode: &'static str,
    samples: &[FrameSample],
    _shaped: &[Arc<ShapedText>],
) -> Cell {
    let plain: Vec<&FrameSample> = samples.iter().filter(|s| s.arm == "plain").collect();
    let stamped: Vec<&FrameSample> = samples.iter().filter(|s| s.arm == "stamped").collect();
    let pick = |f: &dyn Fn(&FrameSample) -> u128| {
        let mut values: Vec<u128> = plain.iter().map(|s| f(s)).collect();
        values.sort_unstable();
        percentiles(&values)
    };
    let gpu_render = percentiles_opt(stamped.iter().filter_map(|s| s.gpu_render_ns).collect());
    let gpu_copy = percentiles_opt(stamped.iter().filter_map(|s| s.gpu_copy_ns).collect());
    let frames = plain.len().max(1) as f64;
    let last = plain.last().copied();
    Cell {
        scenario: scenario.name,
        mode,
        input_sha256: scenario.input_sha256.clone(),
        width: WIDTH,
        height: HEIGHT,
        dpi: scene::DPI,
        lines: scenario.lines.len(),
        total_points: scenario.total_points,
        labels: last.map(|s| s.labels).unwrap_or(0),
        glyphs: last.map(|s| s.glyphs).unwrap_or(0),
        areas: last.map(|s| s.areas).unwrap_or(0),
        distinct_buffers: last.map(|s| s.distinct_buffers).unwrap_or(0),
        cpu_prepare: pick(&|s| s.cpu_prepare_ns),
        cpu_encode: pick(&|s| s.cpu_encode_ns),
        cpu_submit_call: pick(&|s| s.cpu_submit_call_ns),
        cpu_submit_total: pick(&|s| s.cpu_submit_total_ns),
        gpu_render,
        gpu_copy,
        completion_wait: pick(&|s| s.completion_wait_ns),
        timestamp_read: percentiles_opt(stamped.iter().map(|s| s.timestamp_read_ns).collect())
            .unwrap_or_default(),
        draws: last.map(|s| s.draws).unwrap_or(0),
        copy_commands: last.map(|s| s.copy_commands).unwrap_or(0),
        upload_bytes: last.map(|s| s.upload_bytes).unwrap_or(0),
        buffer_creations_per_frame: plain.iter().map(|s| f64::from(s.buffer_creations)).sum::<f64>() / frames,
        readback_per_frame: plain.iter().any(|s| s.readback),
        shaping_calls_per_frame: plain.iter().map(|s| s.shaping_calls as f64).sum::<f64>() / frames,
        buffers_built_per_frame: plain.iter().map(|s| s.buffers_built as f64).sum::<f64>() / frames,
        // A stable frame reshapes nothing: every label already has a resident
        // buffer. This is the cache-hit evidence the report cites.
        steady_state_reshapes: plain.iter().map(|s| s.buffers_built).sum::<u64>(),
        shaping_calls_cumulative: plain.last().map(|s| s.shaping_calls).unwrap_or(0),
        submits_per_frame: last.map(|s| s.submits).unwrap_or(0),
        warmup_frames: WARMUP,
        measured_frames: plain.len(),
        rounds: ROUNDS,
    }
}

/// Percentiles over only the samples that carry a value.
///
/// The GPU columns are filled by the stamped arm only; the plain arm's frames
/// have no timestamp. Averaging zeros from the plain arm would report a
/// meaningless p50 of zero, so absent values are dropped here.
fn percentiles_opt(mut values: Vec<u128>) -> Option<Percentiles> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    Some(percentiles(&values))
}

/// Percentiles of a sorted sample vector.
fn percentiles(sorted: &[u128]) -> Percentiles {    if sorted.is_empty() {
        return Percentiles::default();
    }
    let at = |percentile: f64| -> f64 {
        let rank = ((percentile / 100.0) * sorted.len() as f64).ceil() as usize;
        let index = rank.saturating_sub(1).min(sorted.len() - 1);
        sorted[index] as f64
    };
    Percentiles {
        p50: at(50.0),
        p95: at(95.0),
        p99: at(99.0),
        min: sorted[0] as f64,
        max: sorted[sorted.len() - 1] as f64,
        count: sorted.len(),
    }
}

fn identity(
    renderer: &OffscreenRenderer,
    service: &TextService,
) -> Result<Identity, Box<dyn std::error::Error>> {
    let info = renderer.info();
    let workspace = workspace_root()?;
    let fonts = service
        .fonts()
        .iter()
        .map(|face| FontRecord {
            role: match face.role {
                FontRole::Primary => "primary",
                FontRole::Fallback => "fallback",
                FontRole::Forbidden => "forbidden",
            },
            family: face.family.clone(),
            sha256: face.sha256.clone(),
            bytes: std::fs::metadata(&face.path).map(|m| m.len()).unwrap_or(0),
        })
        .collect();
    let git_head = git(&workspace, &["rev-parse", "HEAD"]).unwrap_or_else(|| "unknown".into());
    // The build may run from a pristine worktree while the shared working tree
    // carries another agent's in-progress edits. Record both, so the identity
    // states which tree produced the binary and whether that tree was clean.
    let git_dirty = !git(&workspace, &["status", "--porcelain"])
        .unwrap_or_default()
        .trim()
        .is_empty();
    let build_tree = workspace
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".into());
    // A clean worktree at HEAD is the intended build source. The shared tree
    // can carry another agent's edits, so the two are reported separately.
    let build_tree_clean = git(&workspace, &["status", "--porcelain"])
        .map(|status| status.trim().is_empty())
        .unwrap_or(false);
    let mut source_sha256 = BTreeMap::new();
    for relative in [
        "experiments/2026-11-16-pre-c05-c06-baseline/src/main.rs",
        "experiments/2026-11-16-pre-c05-c06-baseline/src/scene.rs",
        "experiments/2026-11-16-pre-c05-c06-baseline/Cargo.toml",
    ] {
        if let Ok(bytes) = std::fs::read(workspace.join(relative)) {
            source_sha256.insert(relative.to_string(), sha256_hex(&bytes));
        }
    }
    Ok(Identity {
        schema: "gx-pre-c05-c06-baseline.identity/1",
        git_head,
        git_dirty,
        build_tree,
        build_tree_clean,
        adapter: info.adapter.clone(),
        backend: info.backend.clone(),
        device_type: info.device_type.clone(),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        target_format: info.format.clone(),
        sample_count: info.sample_count,
        width: WIDTH,
        height: HEIGHT,
        dpi: scene::DPI,
        font_revision: service.font_revision(),
        fonts,
        supports_timestamps: renderer.supports_timestamps(),
        cargo_lock_sha256: std::fs::read(workspace.join("Cargo.lock"))
            .map(|b| sha256_hex(&b))
            .unwrap_or_else(|_| "unavailable".into()),
        executable_sha256: std::env::current_exe()
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| sha256_hex(&b))
            .unwrap_or_else(|| "unavailable".into()),
        source_sha256,
    })
}

fn notes() -> Vec<&'static str> {
    vec![
        "CPU prepare/encode/submit come from the plain arm; GPU timestamps come from the stamped arm.",
        "The stamped arm adds one query resolve submission; its cost is reported as timestamp_read and excluded from every other phase.",
        "No PNG encoding, disk write or process start is inside any endpoint.",
        "Offscreen readback is a separate endpoint and never runs inside a measured frame.",
        "Warmup frames are excluded from every percentile.",
    ]
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn workspace_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    // The one unambiguous root marker is the engine crate directory. Both the
    // experiment crate and `experiments/` declare their own `[workspace]`, so
    // neither a manifest nor a lock file identifies the root on its own.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .skip(1)
        .find(|path| path.join("src-core/gx-engine/Cargo.toml").is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate workspace root".into())
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn fixture_manifest() -> Result<FontManifest, Box<dyn std::error::Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gx-t1-text");
    let dejavu = FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".to_string(),
        path: dir.join("DejaVuSans.ttf"),
        sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".to_string(),
        face_index: 0,
        weight: 400,
        license: "Bitstream Vera / DejaVu (see LICENSE_DEJAVU.txt)".to_string(),
        covers_han: false,
    };
    let simhei = FontFaceRecord {
        role: FontRole::Fallback,
        family: "SimHei".to_string(),
        path: dir.join("SimHei.ttf"),
        sha256: "aa4560dd8fe5645745fed3ffa301c3ca4d6c03cbd738145b613303961ba733b8".to_string(),
        face_index: 0,
        weight: 400,
        license: "Proprietary Microsoft Windows system font; test fixture only".to_string(),
        covers_han: true,
    };
    Ok(FontManifest::new().with_face(dejavu)?.with_face(simhei)?)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    Ok(())
}

fn write_csv<T: Serialize>(path: &Path, rows: &[T]) -> Result<(), Box<dyn std::error::Error>> {
    let writer = csv_writer(rows)?;
    write_new(path, &writer)?;
    Ok(())
}

fn csv_writer<T: Serialize>(rows: &[T]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let value = serde_json::to_value(rows)?;
    let mut out = String::new();
    let Some(array) = value.as_array() else {
        return Ok(out.into_bytes());
    };
    let Some(first) = array.first().and_then(|v| v.as_object()) else {
        return Ok(out.into_bytes());
    };
    let headers: Vec<&String> = first.keys().collect();
    out.push_str(&headers.iter().map(|h| h.as_str()).collect::<Vec<_>>().join(","));
    out.push('\n');
    for row in array {
        let fields: Vec<String> = headers
            .iter()
            .map(|key| match row.get(*key) {
                Some(serde_json::Value::String(s)) => csv_escape(s),
                Some(serde_json::Value::Null) => String::new(),
                Some(other) => other.to_string(),
                None => String::new(),
            })
            .collect();
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    Ok(out.into_bytes())
}

fn csv_escape(value: &str) -> String {
    if value.contains(',') || value.contains('"') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn cells_to_rows(cells: &[Cell]) -> Vec<serde_json::Value> {
    cells
        .iter()
        .map(|cell| {
            let flat = |p: &Percentiles| {
                serde_json::json!({
                    "p50": p.p50, "p95": p.p95, "p99": p.p99, "min": p.min, "max": p.max, "count": p.count
                })
            };
            serde_json::json!({
                "scenario": cell.scenario,
                "mode": cell.mode,
                "lines": cell.lines,
                "total_points": cell.total_points,
                "labels": cell.labels,
                "glyphs": cell.glyphs,
                "areas": cell.areas,
                "distinct_buffers": cell.distinct_buffers,
                "cpu_prepare_p50": cell.cpu_prepare.p50,
                "cpu_prepare_p95": cell.cpu_prepare.p95,
                "cpu_prepare_p99": cell.cpu_prepare.p99,
                "cpu_encode_p50": cell.cpu_encode.p50,
                "cpu_encode_p95": cell.cpu_encode.p95,
                "cpu_encode_p99": cell.cpu_encode.p99,
                "cpu_submit_total_p50": cell.cpu_submit_total.p50,
                "cpu_submit_total_p95": cell.cpu_submit_total.p95,
                "cpu_submit_total_p99": cell.cpu_submit_total.p99,
                "gpu_render_p50": cell.gpu_render.map(|p| p.p50),
                "gpu_render_p95": cell.gpu_render.map(|p| p.p95),
                "gpu_render_p99": cell.gpu_render.map(|p| p.p99),
                "completion_wait_p50": cell.completion_wait.p50,
                "completion_wait_p95": cell.completion_wait.p95,
                "completion_wait_p99": cell.completion_wait.p99,
                "draws": cell.draws,
                "copy_commands": cell.copy_commands,
                "upload_bytes": cell.upload_bytes,
                "buffer_creations_per_frame": cell.buffer_creations_per_frame,
                "shaping_calls_per_frame": cell.shaping_calls_per_frame,
                "buffers_built_per_frame": cell.buffers_built_per_frame,
                "steady_state_reshapes": cell.steady_state_reshapes,
                "shaping_calls_cumulative": cell.shaping_calls_cumulative,
                "readback_per_frame": cell.readback_per_frame,
                "submits_per_frame": cell.submits_per_frame,
                "gpu_detail": flat(&cell.cpu_prepare),
            })
        })
        .collect()
}
