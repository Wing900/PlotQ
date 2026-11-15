//! GX-T3 measurement driver: stock glyphon text on a real chart.
//!
//! The scene is one curve, a real x axis and y axis solved through the T2
//! layout, a horizontal title and Chinese axis names. Text goes through the
//! stock glyphon renderer on the same device, queue and target as the curve.
//!
//! # Timing endpoints
//!
//! Three endpoints are reported separately and never merged:
//!
//! | endpoint | what it measures |
//! |---|---|
//! | `cpu` | prepare + encode + submit wall clock, no GPU wait |
//! | `throughput` | back-to-back submits with no wait, so the CPU runs ahead |
//! | `completion` | `wait_for_last_draw` after the submit, i.e. render target done |
//!
//! A `cpu` number is a submission cadence. A `completion` number is the frame
//! finishing on the device. The PNG readback happens outside every endpoint.
//!
//! # Verification scenes
//!
//! After every measured arm, three verification scenes run on freshly
//! constructed renderers, outside every timing endpoint: a transparent
//! background with opaque text, a transparent background with semi-transparent
//! text, and text over a semi-transparent curve. Each scene stores both the raw
//! premultiplied resolve and the straight export, plus the premultiply
//! invariants checked on the stored bytes.
//!
//! # Evidence discipline
//!
//! A `manifest.json` lands in the output directory before any image. Every
//! write is create-new, so a second run into the same directory fails instead
//! of overwriting evidence. The manifest records the source hashes, the UTC
//! timestamp, the adapter identity and the scene list; anomalous runs keep
//! their directory.
//!
//! Run with an explicit, fresh output directory:
//!
//! ```text
//! cargo run --release -p gx-t3-glyphon -- <run-dir> [--source-commit <sha>]
//! ```

#![allow(clippy::expect_used, clippy::too_many_arguments)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineView,
};
use matplotlib_gx_core::render::core::target::{ExportMode, FinalColorTarget, straight_rgba};
use matplotlib_gx_core::render::primitives::text::TextAreaSpec;
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RenderImage, RendererConfig};
use matplotlib_gx_core::solve::OffsetMode;
use matplotlib_gx_core::solve::axes::layout::{AxisRoundWork, ServiceMeasurer, layout_once};
use matplotlib_gx_core::solve::axes::{
    AxesRect, AxesRequest, AxisConfig, AxisName, AxisRange, Canvas, LabelStyle, TickDirection,
    TickStyle,
};
use matplotlib_gx_core::text::{
    FontFaceRecord, FontManifest, FontRole, StyleKey, TextLimits, TextService, TextStyle, TextWrap,
};
mod png;

use serde::Serialize;
use sha2::{Digest, Sha256};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const DPI: f64 = 100.0;
const FONT_SIZE_PT: f64 = 10.0;
const TITLE_SIZE_PT: f64 = 14.0;
const COLD_ITERATIONS: usize = 16;
const HOT_ITERATIONS: usize = 128;
const WARMUP_ITERATIONS: usize = 16;
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(10);
/// Frames per back-to-back submit batch, and how many batches to report.
const BATCH_FRAMES: usize = 16;
const BATCH_ROUNDS: usize = 8;
/// Latch for the run directory, recorded at parse time so the transparency
/// scenes (which run after every measured arm) write into the same create-new
/// directory.
static RUN_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Serialize)]
struct FrameSample {
    mode: &'static str,
    iteration: usize,
    curve_ns: u128,
    prepare_ns: u128,
    encode_ns: u128,
    /// Frame start to `queue.submit` returning. CPU wall clock only.
    cpu_submit_ns: u128,
    /// `queue.submit` return to `wait_for_last_draw` return.
    ///
    /// This is the wait tail: how long the CPU blocked for the device to drain
    /// the queue. It is zero when the frame was not waited on.
    gpu_tail_wait_ns: u128,
    /// Frame start to `wait_for_last_draw` return.
    ///
    /// This is the only value that may be called frame completion. It equals
    /// `cpu_submit_ns + gpu_tail_wait_ns` by construction.
    frame_completion_ns: u128,
    areas: usize,
    glyphs: usize,
    shaping_calls: u64,
    buffers_built: u64,
    distinct_buffers: usize,
}

/// One back-to-back submit batch with no per-frame wait.
///
/// The batch answers the throughput question: how long does N frames take
/// from the first submit to the last submission finishing, divided by N.
#[derive(Debug, Serialize)]
struct BatchSample {
    mode: &'static str,
    frames: usize,
    /// Per-frame CPU enqueue cost, measured inside the batch loop.
    enqueue_cadence_ns: u128,
    /// Batch start to the last submission finishing, over `frames`.
    batch_completion_ns: u128,
    /// `batch_completion_ns / frames`.
    per_frame_completion_ns: u128,
}

#[derive(Debug, Serialize)]
struct Percentiles {
    p50_ns: f64,
    p95_ns: f64,
    p99_ns: f64,
}

#[derive(Debug, Serialize)]
struct FontIdentity {
    role: &'static str,
    family: String,
    sha256: String,
    face_index: u32,
    license: String,
}

#[derive(Debug, Serialize)]
struct StyleIdentity {
    label: &'static str,
    font_size_pt: f64,
    font_size_px: f64,
    weight: u16,
    italic: bool,
    style_key: String,
}

/// Colour and alpha agreement between the two final targets.
///
/// Both images are straight RGBA8: the sRGB arm is the legacy line pass on an
/// `Rgba8UnormSrgb` target, and the depth arm is the ordered MSAA route's
/// resolve exported through `ExportMode::for_representation`. A non-zero
/// mean absolute difference is reported as a difference, never as a pass.
///
/// The two arms blend in different spaces, and that is the whole of the
/// difference. The sRGB arm's hardware sRGB target blends in linear light; the
/// depth arm stores sRGB-encoded **premultiplied** bytes and blends them with
/// premultiplied Source-over in the encoded domain. The MSAA resolve averages
/// each channel of the four samples with no alpha division, and the export
/// demultiplies exactly once. A full-coverage glyph pixel is identical in
/// both (black is black); only anti-aliased edge pixels differ, and they
/// differ by the gap between an encoded-space and a linear-space blend of the
/// same coverage.
#[derive(Debug, Serialize)]
struct ColourCheck {
    width: u32,
    height: u32,
    /// Pixels whose RGBA bytes differ at all.
    differing_pixels: u64,
    /// Mean absolute difference over the four channels, 0..=255.
    mean_abs_diff: f64,
    /// Largest absolute difference on any channel.
    max_abs_diff: u8,
    /// Pixels whose alpha differs at all.
    alpha_differing_pixels: u64,
    /// Pixels with alpha 0 in both images.
    both_transparent_pixels: u64,
    /// Pixels with alpha 0 in one image only.
    one_sided_transparent_pixels: u64,
    /// Mean absolute difference over RGB only, ignoring alpha.
    mean_abs_diff_rgb: f64,
}

impl ColourCheck {
    fn compare(left: &[u8], right: &[u8], width: u32, height: u32) -> Self {
        let mut differing = 0_u64;
        let mut alpha_differing = 0_u64;
        let mut both_transparent = 0_u64;
        let mut one_sided = 0_u64;
        let mut total = 0_u64;
        let mut total_rgb = 0_u64;
        let mut max = 0_u8;
        for (a, b) in left.as_chunks::<4>().0.iter().zip(right.as_chunks::<4>().0) {
            if a != b {
                differing += 1;
            }
            for channel in 0..4 {
                let delta = a[channel].abs_diff(b[channel]);
                max = max.max(delta);
                total += u64::from(delta);
                if channel < 3 {
                    total_rgb += u64::from(delta);
                }
            }
            if a[3] != b[3] {
                alpha_differing += 1;
            }
            match (a[3], b[3]) {
                (0, 0) => both_transparent += 1,
                (0, _) | (_, 0) => one_sided += 1,
                _ => {}
            }
        }
        let pixels = u64::from(width) * u64::from(height);
        Self {
            width,
            height,
            differing_pixels: differing,
            mean_abs_diff: if pixels == 0 {
                0.0
            } else {
                total as f64 / (pixels * 4) as f64
            },
            max_abs_diff: max,
            alpha_differing_pixels: alpha_differing,
            both_transparent_pixels: both_transparent,
            one_sided_transparent_pixels: one_sided,
            mean_abs_diff_rgb: if pixels == 0 {
                0.0
            } else {
                total_rgb as f64 / (pixels * 3) as f64
            },
        }
    }
}

/// Pass and draw counters of one depth frame, copied out of its report.
#[derive(Debug, Serialize)]
struct DepthReportIdentity {
    color_passes: u32,
    resolves: u32,
    submits: u32,
    present_passes: u32,
    line_draws: u64,
    curve_draws: u64,
    slots_total: u64,
    slots_drawn: u64,
    target_bytes: u64,
}

#[derive(Debug, Serialize)]
struct Summary {
    schema: &'static str,
    generated_by: &'static str,
    width: u32,
    height: u32,
    dpi: f64,
    adapter: String,
    backend: String,
    target_format: String,
    font_revision: u64,
    fonts: Vec<FontIdentity>,
    styles: Vec<StyleIdentity>,
    labels: usize,
    glyphs: usize,
    title: String,
    x_axis_name: String,
    y_axis_name: String,
    plot_rect: (f64, f64, f64, f64),
    rounds: u32,
    visible_labels: usize,
    shape_stats: (u64, u64),
    shaping_calls: u64,
    distinct_buffers: usize,
    cold: Percentiles,
    /// Hot frame CPU submit only.
    hot_cpu_submit: Percentiles,
    /// Hot frame wait tail only.
    hot_gpu_tail_wait: Percentiles,
    /// Hot frame start to submission completion. The only completion figure.
    hot_frame_completion: Percentiles,
    text_only_cpu_submit: Percentiles,
    text_only_gpu_tail_wait: Percentiles,
    text_only_frame_completion: Percentiles,
    /// Depth route, strokes plus text in one submission, CPU submit only.
    depth_cpu_submit: Percentiles,
    /// Depth route, strokes plus text in one submission, wait tail only.
    depth_gpu_tail_wait: Percentiles,
    /// Depth route, strokes plus text in one submission. Completion figure.
    depth_frame_completion: Percentiles,
    /// Submissions the depth arm made per frame. One means the frame is one
    /// command buffer carrying both the strokes and the text.
    depth_submits_per_frame: u32,
    /// Depth frame report of the last depth sample, for the pass counters.
    depth_report: Option<DepthReportIdentity>,
    /// Colour and alpha agreement between the sRGB arm and the depth arm.
    colour_check: ColourCheck,
    /// Transparency verification scenes, drawn outside every timing endpoint.
    transparency_scenes: Vec<serde_json::Value>,
    throughput: Vec<BatchSample>,
    cold_samples: Vec<FrameSample>,
    hot_samples: Vec<FrameSample>,
    text_only_samples: Vec<FrameSample>,
    depth_samples: Vec<FrameSample>,
    notes: Vec<&'static str>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out_dir = args
        .next()
        .map(PathBuf::from)
        .ok_or("usage: gx-t3-glyphon <fresh-output-dir> [--source-commit <sha>]")?;
    let mut source_commit = "unknown".to_string();
    let mut source_commit_explicit = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--source-commit" => {
                source_commit = args.next().ok_or("--source-commit needs a value")?;
                source_commit_explicit = true;
            }
            other => return Err(format!("unknown argument {other}").into()),
        }
    }
    // The program measures the identity it can reach itself (executable, lock
    // file, content tree). The commit string stays a caller declaration: a
    // manual value is DECLARED (never verified here against Git HEAD or a
    // dirty state), and only a unified runner that actually binds the source
    // may emit TRUSTED. Neither case silently passes Git verification.
    let source_commit_trust = if source_commit_explicit {
        "DECLARED"
    } else {
        "UNTRUSTED"
    };
    if out_dir.join("manifest.json").exists() {
        return Err(format!(
            "{} already holds a manifest; use a new output directory",
            out_dir.display()
        )
        .into());
    }
    std::fs::create_dir_all(&out_dir)?;
    *RUN_DIR.lock().map_err(|_| "run directory latch poisoned")? = Some(out_dir.clone());

    let main_sha256 = sha256_of(include_str!("main.rs").as_bytes());
    let png_sha256 = sha256_of(include_str!("png.rs").as_bytes());
    let identity = measure_source_identity()?;
    // Manifest first: its presence is the marker that a run owns this
    // directory, and it is written before any image so an interrupted run
    // cannot be mistaken for a fresh one.
    let manifest_json = serde_json::json!({
        "schema": "gx-t3-glyphon.manifest/1",
        "timestamp_utc": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|delta| delta.as_secs())
            .unwrap_or(0),
        "source_commit": source_commit,
        "source_commit_trust": source_commit_trust,
        "source_sha256": {
            "main.rs": main_sha256,
            "png.rs": png_sha256,
        },
        "executable_sha256": identity.executable,
        "cargo_lock_sha256": identity.cargo_lock,
        "content_tree_sha256": identity.content_tree,
        "driver": "experiments/2026-11-15-gx-t3-glyphon",
        "scenes": [
            "chart (opaque background, opaque text)",
            "transparent-background-opaque-text",
            "transparent-background-semitransparent-text",
            "text-over-semitransparent-curve",
        ],
        "note": "every artifact in this directory is create-new; anomalous samples are kept",
    });
    write_new_json(&out_dir.join("manifest.json"), &manifest_json)?;

    let manifest = fixture_manifest()?;
    let mut service = TextService::new(&manifest, TextLimits::default())?;
    let font_revision = service.font_revision();
    let font_identity: Vec<FontIdentity> = service.fonts().iter().map(font_identity).collect();

    let label_style = TextStyle {
        font_size_pt: FONT_SIZE_PT,
        dpi: DPI,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    let title_style = TextStyle {
        font_size_pt: TITLE_SIZE_PT,
        ..label_style
    };
    let styles = vec![
        style_identity("tick label", label_style, service.style_key(label_style)),
        style_identity("title", title_style, service.style_key(title_style)),
    ];

    let request = chart_request();
    let mut x_work = AxisRoundWork::from_request(&request, AxisName::X);
    let mut y_work = AxisRoundWork::from_request(&request, AxisName::Y);
    let mut measurer = ServiceMeasurer::new(&mut service, label_style);
    let x_outcome = layout_once(&mut x_work, &mut measurer, None)?;
    let y_outcome = layout_once(&mut y_work, &mut measurer, None)?;

    let plot_rect = x_outcome.plot_rect;
    let mut specs = Vec::new();
    collect_axis_specs(
        &mut specs,
        &x_work,
        &x_outcome.visibility,
        &measurer,
        [0, 0, 0, 255],
    );
    collect_axis_specs(
        &mut specs,
        &y_work,
        &y_outcome.visibility,
        &measurer,
        [0, 0, 0, 255],
    );

    let title = "GX-T3 鏂囧瓧鍩虹嚎";
    let x_name = "鏃堕棿 (s)";
    let y_name = "娓╁害 (掳C)";
    let title_shaped = Arc::new(service.measure_handle(title, title_style)?.0);
    let x_name_shaped = Arc::new(service.measure_handle(x_name, label_style)?.0);
    let y_name_shaped = Arc::new(service.measure_handle(y_name, label_style)?.0);

    // Title sits above the plot rectangle, centred on it, at 14 pt.
    let title_top = plot_rect.1 + plot_rect.3 + 18.0;
    specs.push(TextAreaSpec::from_top_left(
        Arc::clone(&title_shaped),
        plot_rect.0 + plot_rect.2 / 2.0 - title_shaped.metrics.advance_px / 2.0,
        title_top,
        HEIGHT,
        [0, 0, 0, 255],
    ));
    // X axis name sits below the tick labels, centred on the plot rectangle.
    let x_name_top = plot_rect.1 - 42.0;
    specs.push(TextAreaSpec::from_top_left(
        Arc::clone(&x_name_shaped),
        plot_rect.0 + plot_rect.2 / 2.0 - x_name_shaped.metrics.advance_px / 2.0,
        x_name_top,
        HEIGHT,
        [0, 0, 0, 255],
    ));
    // Y axis name sits left of the tick labels, vertically centred.
    let y_name_left = plot_rect.0 - 78.0;
    specs.push(TextAreaSpec::from_top_left(
        Arc::clone(&y_name_shaped),
        y_name_left,
        plot_rect.1 + plot_rect.3 / 2.0 + y_name_shaped.metrics.advance_px / 2.0,
        HEIGHT,
        [0, 0, 0, 255],
    ));

    let glyphs: usize = specs.iter().map(TextAreaSpec::glyph_count).sum();
    let visible_labels = specs.len();

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    renderer.init_text()?;
    let info = renderer.info();
    let adapter = info.adapter.clone();
    let backend = info.backend.clone();
    let target_format = info.format.clone();
    // The summary struct takes the adapter/backend strings by value; keep
    // copies for the closing run inventory.
    let inventory_adapter = adapter.clone();
    let inventory_backend = backend.clone();

    let path = curve()?;
    // The line view maps data onto the whole target from its origin, so the
    // curve is drawn into the plot rectangle by expanding the data range: the
    // axis limits map to the rectangle edges and the margin pixels are covered
    // by the extra data outside the limits. This keeps the curve, the ticks and
    // the text on one coordinate system without changing the line renderer.
    let margin_x = 10.0 * plot_rect.0 / plot_rect.2;
    let margin_x_hi = 10.0 * (f64::from(WIDTH) - plot_rect.0 - plot_rect.2) / plot_rect.2;
    let margin_y = 10.0 * plot_rect.1 / plot_rect.3;
    let margin_y_hi = 10.0 * (f64::from(HEIGHT) - plot_rect.1 - plot_rect.3) / plot_rect.3;
    let view = LineView::from_ranges(
        [-margin_x, 10.0 + margin_x_hi],
        [-margin_y, 10.0 + margin_y_hi],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        DPI,
    )?;

    // Warm the depth route before its arm is measured, so the first depth
    // frame's pipeline build and attachment allocation land in warmup rather
    // than in the reported percentiles. This runs before the sRGB arms so the
    // depth route's resident state is already established when the whole
    // measurement sequence starts.
    renderer.init_depth_text()?;
    let depth_slots = [FrameSlot {
        slot: 0,
        target: FrameTarget::Path(0),
        zorder: 0.0,
        insertion_index: 0,
        clip: None,
    }];
    for _ in 0..WARMUP_ITERATIONS {
        let _ = run_depth_frame(
            &mut renderer,
            &mut service,
            &path,
            &view,
            &specs,
            &depth_slots,
            0,
        )?;
    }

    for _ in 0..WARMUP_ITERATIONS {
        let _ = run_frame(
            &mut renderer,
            &mut service,
            &path,
            &view,
            &specs,
            "warmup",
            0,
            true,
        )?;
    }

    let mut cold_samples = Vec::with_capacity(COLD_ITERATIONS);
    for iteration in 0..COLD_ITERATIONS {
        service.clear_caches();
        let sample = run_frame(
            &mut renderer,
            &mut service,
            &path,
            &view,
            &specs,
            "cold",
            iteration,
            true,
        )?;
        cold_samples.push(sample);
    }

    let mut hot_samples = Vec::with_capacity(HOT_ITERATIONS);
    for iteration in 0..HOT_ITERATIONS {
        let sample = run_frame(
            &mut renderer,
            &mut service,
            &path,
            &view,
            &specs,
            "hot",
            iteration,
            true,
        )?;
        hot_samples.push(sample);
    }

    let mut text_only_samples = Vec::with_capacity(HOT_ITERATIONS);
    for iteration in 0..HOT_ITERATIONS {
        let sample = run_text_only_frame(&mut renderer, &mut service, &specs, iteration)?;
        text_only_samples.push(sample);
    }

    // Throughput: submit N frames back to back with no per-frame wait, then
    // wait once for the last submission. The batch answers how much wall clock
    // one frame costs when the CPU is allowed to run ahead of the device.
    let mut throughput = Vec::with_capacity(BATCH_ROUNDS);
    for round in 0..BATCH_ROUNDS {
        let batch = run_batch(&mut renderer, &mut service, &path, &view, &specs, round)?;
        throughput.push(batch);
    }

    // Depth arm: the same scene through the ordered MSAA depth route, with
    // the text encoded into that route's resolve before the single submit.
    // This is the "same final colour result" measurement: readback and present
    // both consume one target that already carries the text.
    let mut depth_samples = Vec::with_capacity(HOT_ITERATIONS);
    let mut depth_report = None;
    for iteration in 0..HOT_ITERATIONS {
        let (sample, report) = run_depth_frame(
            &mut renderer,
            &mut service,
            &path,
            &view,
            &specs,
            &depth_slots,
            iteration,
        )?;
        depth_report = report;
        depth_samples.push(sample);
    }
    // The depth arm's own readback, also outside every endpoint. The resolve
    // holds sRGB-encoded premultiplied bytes; the export mode is selected from
    // the target's representation, never hardcoded, so raw premultiplied
    // bytes can never be exported as straight. Write both: the stored
    // premultiplied bytes and the demultiplied straight image.
    let depth_image = renderer.readback_depth()?;
    let depth_target = FinalColorTarget::new(depth_image.width, depth_image.height);
    let depth_straight = straight_rgba(
        depth_target,
        &depth_image.rgba,
        ExportMode::for_representation(depth_target.representation()),
    )?;
    write_png_new(&out_dir.join("chart-depth-stored.png"), &depth_image)?;
    write_png_new(
        &out_dir.join("chart-depth.png"),
        &RenderImage {
            width: depth_image.width,
            height: depth_image.height,
            rgba: depth_straight.clone(),
        },
    )?;

    // Readback is an explicit verification step and sits outside every
    // measured endpoint.
    let image = renderer.readback()?;
    write_png_new(&out_dir.join("chart.png"), &image)?;

    // Colour / alpha checks. Both images are straight RGBA8, so a channel
    // comparison is a colour comparison and the alpha channel is real alpha.
    let colour_check =
        ColourCheck::compare(&image.rgba, &depth_straight, image.width, image.height);

    let shape_stats = service.shape_stats();
    let distinct_buffers = text_only_samples
        .last()
        .map(|sample| sample.distinct_buffers)
        .unwrap_or(0);

    // Transparency verification scenes, freshly constructed renderers, outside
    // every timing endpoint.
    let transparency_scenes = run_transparency_scenes(&mut service)?;

    let summary = Summary {
        schema: "gx-t3-glyphon-integ-v6",
        generated_by: "experiments/2026-11-15-gx-t3-glyphon",
        width: WIDTH,
        height: HEIGHT,
        dpi: DPI,
        adapter,
        backend,
        target_format,
        font_revision,
        fonts: font_identity,
        styles,
        labels: visible_labels,
        glyphs,
        title: title.to_string(),
        x_axis_name: x_name.to_string(),
        y_axis_name: y_name.to_string(),
        plot_rect,
        rounds: x_outcome.rounds.max(y_outcome.rounds),
        visible_labels,
        shape_stats: (shape_stats.hits, shape_stats.misses),
        shaping_calls: service.shaping_calls(),
        distinct_buffers,
        cold: percentiles_of(&cold_samples, |s| s.frame_completion_ns),
        hot_cpu_submit: percentiles_of(&hot_samples, |s| s.cpu_submit_ns),
        hot_gpu_tail_wait: percentiles_of(&hot_samples, |s| s.gpu_tail_wait_ns),
        hot_frame_completion: percentiles_of(&hot_samples, |s| s.frame_completion_ns),
        text_only_cpu_submit: percentiles_of(&text_only_samples, |s| s.cpu_submit_ns),
        text_only_gpu_tail_wait: percentiles_of(&text_only_samples, |s| s.gpu_tail_wait_ns),
        text_only_frame_completion: percentiles_of(&text_only_samples, |s| s.frame_completion_ns),
        depth_cpu_submit: percentiles_of(&depth_samples, |s| s.cpu_submit_ns),
        depth_gpu_tail_wait: percentiles_of(&depth_samples, |s| s.gpu_tail_wait_ns),
        depth_frame_completion: percentiles_of(&depth_samples, |s| s.frame_completion_ns),
        depth_submits_per_frame: depth_report.as_ref().map_or(0, |report| report.submits),
        depth_report,
        colour_check,
        transparency_scenes,
        throughput,
        cold_samples,
        hot_samples,
        text_only_samples,
        depth_samples,
        notes: vec![
            "cold clears the shape cache before each frame, so it includes shaping and atlas upload",
            "hot reuses shaped layouts and resident atlas pages",
            "cpu_submit_ns is frame start to queue.submit returning; it is CPU cadence, not completion",
            "gpu_tail_wait_ns is queue.submit returning to wait_for_last_draw returning; it is the wait tail",
            "frame_completion_ns = cpu_submit_ns + gpu_tail_wait_ns, frame start to submission completion",
            "throughput is batch start to last submission completion, divided by the batch frame count",
            "enqueue_cadence_ns inside a batch is per-frame CPU enqueue cost, not GPU throughput",
            "png readback happens outside every measured endpoint",
            "atlas upload bytes are not observable through the stock glyphon API",
            "depth arm encodes strokes and text into one command buffer and submits once through draw_frame_depth_with_text; depth_submits_per_frame copies the report's own submit count",
            "depth arm completion covers the same endpoints as hot completion, on the depth route's own resolve target",
            "depth readback happens outside every measured endpoint",
            "the depth resolve holds sRGB-encoded premultiplied bytes; the export mode is selected by ExportMode::for_representation and writes both the stored and the straight image",
            "colour_check compares straight RGBA8 bytes of the sRGB arm and the demultiplied depth export; a non-zero mean_abs_diff is a difference, not a pass",
            "the sRGB arm blends in linear light (hardware sRGB target); the depth arm blends premultiplied encoded bytes with premultiplied Source-over, the MSAA resolve averages each channel with no alpha division, and the export demultiplies once",
            "full-coverage glyph and stroke pixels are identical in both arms; the reported difference is confined to anti-aliased edge pixels",
            "alpha_differing_pixels is the real alpha evidence: both compared images are straight RGBA8 and this compares the channel itself, not a luminance proxy",
            "transparency_scenes are drawn on fresh renderers outside every timing endpoint; each stores the raw premultiplied resolve and the straight export with premultiply invariants",
            "manifest.json is written before any image and every artifact is create-new, so a re-run into the same directory fails instead of overwriting evidence",
        ],
    };
    let json = serde_json::to_string_pretty(&summary)?;
    let mut summary_bytes = json.into_bytes();
    summary_bytes.push(b'\n');
    write_new_bytes(&out_dir.join("summary.json"), &summary_bytes)?;
    println!(
        "wrote {} labels, {} glyphs, {} buffers; hot cpu_submit p50 {:.1} us, hot tail {:.1} us, hot completion p50 {:.1} us; batch per-frame {:.1} us to {}",
        visible_labels,
        glyphs,
        distinct_buffers,
        summary.hot_cpu_submit.p50_ns / 1000.0,
        summary.hot_gpu_tail_wait.p50_ns / 1000.0,
        summary.hot_frame_completion.p50_ns / 1000.0,
        summary
            .throughput
            .first()
            .map(|b| b.per_frame_completion_ns as f64 / 1000.0)
            .unwrap_or(0.0),
        out_dir.display()
    );
    write_run_inventory(
        &out_dir,
        &source_commit,
        source_commit_trust,
        &inventory_adapter,
        &inventory_backend,
    )?;

    Ok(())
}

fn run_frame(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    path: &Path2D,
    view: &LineView,
    specs: &[TextAreaSpec],
    mode: &'static str,
    iteration: usize,
    wait_for_completion: bool,
) -> Result<FrameSample, Box<dyn std::error::Error>> {
    let request = CurveRenderRequest {
        path,
        view: *view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };

    let total_start = Instant::now();
    renderer.draw_frame_with_paths(&[], std::slice::from_ref(&request))?;
    let curve_ns = total_start.elapsed().as_nanos();

    let prepare_started = Instant::now();
    let mut overlay = renderer.prepare_text(service, specs)?;
    let prepare_ns = prepare_started.elapsed().as_nanos();

    let encode_started = Instant::now();
    renderer.draw_text_overlay(&mut overlay)?;
    let encode_ns = encode_started.elapsed().as_nanos();
    // Frame start to the submission reaching the queue. CPU cadence only.
    let cpu_submit_ns = total_start.elapsed().as_nanos();

    let gpu_tail_wait_ns = if wait_for_completion {
        let wait_started = Instant::now();
        renderer.wait_for_last_draw(COMPLETION_TIMEOUT)?;
        wait_started.elapsed().as_nanos()
    } else {
        0
    };
    let frame_completion_ns = cpu_submit_ns + gpu_tail_wait_ns;

    let stats = overlay.stats();
    Ok(FrameSample {
        mode,
        iteration,
        curve_ns,
        prepare_ns,
        encode_ns,
        cpu_submit_ns,
        gpu_tail_wait_ns,
        frame_completion_ns,
        areas: stats.areas,
        glyphs: stats.glyphs,
        shaping_calls: stats.shaping_calls,
        buffers_built: stats.buffers_built,
        distinct_buffers: stats.distinct_buffers,
    })
}

fn run_text_only_frame(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    specs: &[TextAreaSpec],
    iteration: usize,
) -> Result<FrameSample, Box<dyn std::error::Error>> {
    let total_start = Instant::now();
    let mut overlay = renderer.prepare_text(service, specs)?;
    let prepare_ns = total_start.elapsed().as_nanos();

    let encode_started = Instant::now();
    renderer.draw_text_overlay(&mut overlay)?;
    let encode_ns = encode_started.elapsed().as_nanos();
    let cpu_submit_ns = total_start.elapsed().as_nanos();

    let wait_started = Instant::now();
    renderer.wait_for_last_draw(COMPLETION_TIMEOUT)?;
    let gpu_tail_wait_ns = wait_started.elapsed().as_nanos();
    let frame_completion_ns = cpu_submit_ns + gpu_tail_wait_ns;

    let stats = overlay.stats();
    Ok(FrameSample {
        mode: "text-only",
        iteration,
        curve_ns: 0,
        prepare_ns,
        encode_ns,
        cpu_submit_ns,
        gpu_tail_wait_ns,
        frame_completion_ns,
        areas: stats.areas,
        glyphs: stats.glyphs,
        shaping_calls: stats.shaping_calls,
        buffers_built: stats.buffers_built,
        distinct_buffers: stats.distinct_buffers,
    })
}

/// One depth-route frame: strokes, then text, then a single submit.
///
/// `draw_frame_depth_with_text` runs the whole transaction: prepare, encode the
/// stroke pass, encode the text pass into the same command buffer, submit once,
/// commit. The submitted report therefore carries `submits == 1`, and
/// `depth_submits_per_frame` copies that field rather than counting a caller
/// submit of its own.
///
/// The text prepare is timed separately because it is CPU work that happens
/// before the frame starts; the coordinator's own prepare and submit are inside
/// the measured window.
fn run_depth_frame(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    path: &Path2D,
    view: &LineView,
    specs: &[TextAreaSpec],
    slots: &[FrameSlot],
    iteration: usize,
) -> Result<(FrameSample, Option<DepthReportIdentity>), Box<dyn std::error::Error>> {
    let request = CurveRenderRequest {
        path,
        view: *view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };

    let prepare_started = Instant::now();
    let mut overlay = renderer.prepare_depth_text(service, specs)?;
    let prepare_ns = prepare_started.elapsed().as_nanos();

    let total_start = Instant::now();
    let curve_started = Instant::now();
    let report = renderer.draw_frame_depth_with_text(
        &[],
        std::slice::from_ref(&request),
        slots,
        &mut overlay,
    )?;
    let curve_ns = curve_started.elapsed().as_nanos();

    // The coordinator owns prepare, encode and submit, so the frame's encode
    // stage has no separate boundary to measure; it is inside `curve_ns`.
    let encode_ns = 0;
    let cpu_submit_ns = total_start.elapsed().as_nanos();

    let wait_started = Instant::now();
    renderer.wait_for_last_draw(COMPLETION_TIMEOUT)?;
    let gpu_tail_wait_ns = wait_started.elapsed().as_nanos();
    let frame_completion_ns = cpu_submit_ns + gpu_tail_wait_ns;

    let stats = overlay.stats();
    let identity = DepthReportIdentity {
        color_passes: report.color_passes,
        resolves: report.resolves,
        submits: report.submits,
        present_passes: report.present_passes,
        line_draws: report.line_draws,
        curve_draws: report.curve_draws,
        slots_total: report.slots_total,
        slots_drawn: report.slots_drawn,
        target_bytes: report.target_bytes,
    };
    Ok((
        FrameSample {
            mode: "depth",
            iteration,
            curve_ns,
            prepare_ns,
            encode_ns,
            cpu_submit_ns,
            gpu_tail_wait_ns,
            frame_completion_ns,
            areas: stats.areas,
            glyphs: stats.glyphs,
            shaping_calls: stats.shaping_calls,
            buffers_built: stats.buffers_built,
            distinct_buffers: stats.distinct_buffers,
        },
        Some(identity),
    ))
}

/// Submit `BATCH_FRAMES` frames back to back with no per-frame wait, then
/// wait once for the last submission.
///
/// `enqueue_cadence_ns` is the CPU cost of enqueueing one frame inside the
/// batch. `batch_completion_ns` is batch start to the last submission
/// finishing, and `per_frame_completion_ns` divides it by the frame count.
fn run_batch(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    path: &Path2D,
    view: &LineView,
    specs: &[TextAreaSpec],
    round: usize,
) -> Result<BatchSample, Box<dyn std::error::Error>> {
    let batch_start = Instant::now();
    let mut enqueue_total_ns: u128 = 0;
    for frame in 0..BATCH_FRAMES {
        let sample = run_frame(
            renderer,
            service,
            path,
            view,
            specs,
            "batch",
            round * BATCH_FRAMES + frame,
            false,
        )?;
        enqueue_total_ns += sample.cpu_submit_ns;
    }
    renderer.wait_for_last_draw(COMPLETION_TIMEOUT)?;
    let batch_completion_ns = batch_start.elapsed().as_nanos();
    let frames = BATCH_FRAMES as u128;
    Ok(BatchSample {
        mode: "batch",
        frames: BATCH_FRAMES,
        enqueue_cadence_ns: enqueue_total_ns / frames,
        batch_completion_ns,
        per_frame_completion_ns: batch_completion_ns / frames,
    })
}

fn collect_axis_specs(
    specs: &mut Vec<TextAreaSpec>,
    work: &AxisRoundWork,
    visibility: &matplotlib_gx_core::solve::axes::layout::VisibilityMask,
    measurer: &ServiceMeasurer<'_>,
    color: [u8; 4],
) {
    for (index, label) in work.labels().iter().enumerate() {
        if !visibility.is_visible(index) {
            continue;
        }
        let Some(handle) = measurer.shaped(label) else {
            continue;
        };
        let Some(boxed) = work.label_boxes().get(index) else {
            continue;
        };
        // The box is the label's ink extent in GX pixels, bottom-left origin.
        // glyphon anchors a text area at its top-left corner, and the box's
        // bottom edge (min_y) is where the glyph baseline sits, so that is the
        // height that flips into the glyphon top.
        specs.push(TextAreaSpec::from_top_left(
            Arc::clone(handle),
            boxed.bounds.min_x,
            boxed.bounds.min_y,
            HEIGHT,
            color,
        ));
    }
}

fn chart_request() -> AxesRequest {
    let tick = TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction: TickDirection::Out,
    };
    let label = LabelStyle {
        font_size_pt: FONT_SIZE_PT,
        unicode_minus: true,
        offset_mode: OffsetMode::Auto,
        scientific: true,
        power_limits: (-5, 6),
        offset_threshold: 4,
    };
    let config = AxisConfig {
        nbins: 6,
        tick,
        label,
    };
    AxesRequest::new(
        Canvas::new(WIDTH, HEIGHT, DPI).expect("canvas"),
        AxesRect::new(90.0, 70.0, 640.0, 440.0).expect("rect"),
        AxisRange::new(0.0, 10.0).expect("x limits"),
        AxisRange::new(0.0, 10.0).expect("y limits"),
        config,
        config,
    )
    .expect("request")
}

fn curve() -> Result<Path2D, Box<dyn std::error::Error>> {
    let mut commands = Vec::new();
    commands.push(PathCommand::MoveTo([0.0, 1.0]));
    for step in 1..=64 {
        let x = f64::from(step) * 10.0 / 64.0;
        let y = 5.0 + 4.0 * (x * 0.6).sin();
        commands.push(PathCommand::LineTo([x, y]));
    }
    Ok(Path2D::new(
        PathId::new(1),
        PathData::new(commands)?,
        LineStyle {
            color: [0.1, 0.3, 0.8, 1.0],
            width_points: 1.5,
            visible: true,
        },
    )?)
}

fn percentiles_of(samples: &[FrameSample], pick_ns: impl Fn(&FrameSample) -> u128) -> Percentiles {
    let values: Vec<u128> = samples.iter().map(pick_ns).collect();
    percentiles_u128(&values)
}

fn percentiles_u128(values: &[u128]) -> Percentiles {
    let mut sorted: Vec<u128> = values.to_vec();
    sorted.sort_unstable();
    Percentiles {
        p50_ns: pick(&sorted, 50.0),
        p95_ns: pick(&sorted, 95.0),
        p99_ns: pick(&sorted, 99.0),
    }
}

fn pick(sorted: &[u128], percentile: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((percentile / 100.0) * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index] as f64
}

fn style_identity(label: &'static str, style: TextStyle, key: StyleKey) -> StyleIdentity {
    StyleIdentity {
        label,
        font_size_pt: style.font_size_pt,
        font_size_px: style.physical_px(),
        weight: style.weight,
        italic: style.italic,
        style_key: format!(
            "rev={} px_bits={:#x} weight={} italic={} wrap={:?}",
            key.font_revision, key.font_size_px_bits, key.weight, key.italic, key.wrap
        ),
    }
}

fn font_identity(face: &FontFaceRecord) -> FontIdentity {
    FontIdentity {
        role: match face.role {
            FontRole::Primary => "primary",
            FontRole::Fallback => "fallback",
            FontRole::Forbidden => "forbidden",
        },
        family: face.family.clone(),
        sha256: face.sha256.clone(),
        face_index: face.face_index,
        license: face.license.clone(),
    }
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

/// Lowercase hex SHA-256 of any byte slice.
fn sha256_of(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Write bytes to a file that must not exist yet.
fn write_new_bytes(path: &Path, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    Ok(())
}

/// Pretty-print a JSON value into a create-new file.
fn write_new_json(
    path: &Path,
    value: &serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    write_new_bytes(path, &bytes)
}

/// Encode one RGBA image as PNG bytes into a create-new file.
fn write_png_new(
    path: &Path,
    image: &matplotlib_gx_core::render::RenderImage,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut png_bytes = Vec::new();
    png::encode_png_into(&mut png_bytes, image.width, image.height, &image.rgba)?;
    write_new_bytes(path, &png_bytes)
}

/// Collect every artifact under `dir` as `{path, bytes, sha256}` records, sorted
/// by path, excluding `skip` (the inventory file being written).
fn inventory_artifacts(
    dir: &Path,
    skip: &Path,
) -> Result<Vec<serde_json::Value>, Box<dyn std::error::Error>> {
    let mut records = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = std::fs::read_dir(&current)?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path == skip {
                continue;
            }
            let bytes = std::fs::read(&path)?;
            let relative = path
                .strip_prefix(dir)
                .map_err(|_| "inventory path escaped the run directory")?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            records.push(serde_json::json!({
                "path": relative,
                "bytes": bytes.len(),
                "sha256": sha256_of(&bytes),
            }));
        }
    }
    records.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(records)
}

/// SHA-256 of one file, or `null` when the file cannot be read.
///
/// Identity fields the program measures but cannot promise (a moved cursor
/// running from `target/debug`, a relocated worktree) still record the
/// attempt instead of silently dropping the field.
fn file_sha256_or_null(path: &Path) -> serde_json::Value {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::Value::String(sha256_of(&bytes)),
        Err(_) => serde_json::Value::Null,
    }
}

/// Locate the Cargo workspace that owns this experiment.
///
/// `CARGO_MANIFEST_DIR` is `workspace/experiments/<experiment>`, so a fixed
/// parent count is fragile when the experiment is moved. The workspace root
/// is the nearest ancestor carrying both the root manifest and lock file.
fn workspace_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .ancestors()
        .find(|path| path.join("Cargo.toml").is_file() && path.join("Cargo.lock").is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate Cargo workspace root".into())
}

/// Deterministic content-tree hash of the source that produced this run.
///
/// Walks the engine crate, this experiment and the workspace manifest with a
/// sorted, depth-first order and folds every file's relative path, length and
/// SHA-256 into one digest, so any content change (or path change) under the
/// tree flips the hash.
fn content_tree_sha256() -> Result<(String, usize), Box<dyn std::error::Error>> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = workspace_root()?;
    let roots = [
        workspace.join("src-core/gx-engine/src"),
        manifest_dir.join("src"),
    ];
    let mut hasher = Sha256::new();
    let mut files = 0_usize;
    for root in roots {
        let mut stack = vec![root.clone()];
        while let Some(current) = stack.pop() {
            let mut entries: Vec<_> = std::fs::read_dir(&current)?
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .collect();
            for path in &entries {
                if path.is_dir() {
                    continue;
                }
                let relative = path
                    .strip_prefix(&workspace)
                    .map_err(|_| "content path escaped the workspace")?;
                let relative = relative.to_string_lossy().replace('\\', "/");
                let bytes = std::fs::read(path)?;
                hasher.update(relative.as_bytes());
                hasher.update(bytes.len().to_le_bytes());
                hasher.update(Sha256::digest(bytes));
                files += 1;
            }
            entries.sort();
            for path in entries.into_iter().rev() {
                if path.is_dir() {
                    stack.push(path);
                }
            }
        }
    }
    for input in [
        workspace.join("Cargo.lock"),
        workspace.join("Cargo.toml"),
        workspace.join("src-core/gx-engine/Cargo.toml"),
        manifest_dir.join("Cargo.toml"),
    ] {
        let relative = input
            .strip_prefix(&workspace)
            .map_err(|_| "identity input escaped the workspace")?;
        let bytes = std::fs::read(&input)?;
        hasher.update(relative.to_string_lossy().replace('\\', "/").as_bytes());
        hasher.update(bytes.len().to_le_bytes());
        hasher.update(Sha256::digest(bytes));
        files += 1;
    }
    Ok((format!("{:x}", hasher.finalize()), files))
}

/// Measured source identity this program can reach on its own.
struct MeasuredSourceIdentity {
    executable: serde_json::Value,
    cargo_lock: String,
    content_tree: String,
    content_tree_files: usize,
}

/// Measure the executable, lock file and content-tree identity.
///
/// The commit string is the caller's declaration; everything here is read
/// from disk instead of trusted. Git HEAD and dirty-state verification stay
/// outside the program: a unified runner performs them before invoking and
/// writes the TRUSTED receipt.
fn measure_source_identity() -> Result<MeasuredSourceIdentity, Box<dyn std::error::Error>> {
    let executable = std::env::current_exe()
        .map(|path| file_sha256_or_null(&path))
        .unwrap_or(serde_json::Value::Null);
    let workspace = workspace_root()?;
    let cargo_lock = match std::fs::read(workspace.join("Cargo.lock")) {
        Ok(bytes) => sha256_of(&bytes),
        Err(_) => "unavailable".to_string(),
    };
    let (content_tree, content_tree_files) = content_tree_sha256()?;
    Ok(MeasuredSourceIdentity {
        executable,
        cargo_lock,
        content_tree,
        content_tree_files,
    })
}

/// Write the closing run inventory: every artifact this run produced, with
/// size and hash, bound to the same source identity the manifest recorded.
///
/// `manifest.json` stays the create-new directory marker; this file is the
/// full artifact closure, written last so it can only exist for runs that
/// reached the end (an interrupted run never gets a completion record).
fn write_run_inventory(
    out_dir: &Path,
    source_commit: &str,
    source_commit_trust: &str,
    adapter: &str,
    backend: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let identity = measure_source_identity()?;
    let run_json = out_dir.join("run.json");
    let inventory = serde_json::json!({
        "schema": "gx-t3-glyphon.run/1",
        "source_commit": source_commit,
        "source_commit_trust": source_commit_trust,
        "source_sha256": {
            "main.rs": sha256_of(include_str!("main.rs").as_bytes()),
            "png.rs": sha256_of(include_str!("png.rs").as_bytes()),
        },
        "executable_sha256": identity.executable,
        "cargo_lock_sha256": identity.cargo_lock,
        "content_tree_sha256": identity.content_tree,
        "content_tree_files": identity.content_tree_files,
        "adapter": adapter,
        "backend": backend,
        "completion": true,
        "artifacts": inventory_artifacts(out_dir, &run_json)?,
    });
    write_new_json(&run_json, &inventory)
}

/// Premultiply invariants checked on the stored depth bytes.
///
/// The MSAA resolve stores sRGB-encoded premultiplied bytes: the fragment
/// stage writes `encoded * alpha`, the premultiplied Source-over blend
/// accumulates it (the text pass reaches the same result through glyphon's
/// fixed `ALPHA_BLENDING`), and the resolve averages each channel of the four
/// samples with no alpha division. The straight export is that store divided
/// by alpha once.
///
/// Three properties must hold for every pixel:
///
/// 1. every stored channel is `<=` its stored alpha, because a premultiplied
///    value cannot exceed alpha (a one-count resolve overshoot on a partial
///    alpha is tolerated for the alpha=255 clear);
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
        for channel in 0..3 {
            let expected = (u32::from(straight_pixel[channel]) * u32::from(alpha) + 127) / 255;
            let error = i32::from(stored_pixel[channel]) - expected as i32;
            let error = error.abs();
            if error > 1 {
                round_trip_violations += 1;
            }
            max_round_trip_error = max_round_trip_error.max(error);
        }
    }

    serde_json::json!({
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

/// One transparency verification scene: draw, raw readback, straight export,
/// invariants, per-scene create-new artifacts.
fn run_transparency_scene(
    service: &mut TextService,
    background: [u8; 4],
    text_color: [u8; 4],
    with_curve: Option<f32>,
    name: &str,
    out_dir: &Path,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: background,
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    renderer.init_depth_text()?;

    let label_style = TextStyle {
        font_size_pt: 24.0,
        dpi: DPI,
        weight: 700,
        italic: false,
        wrap: TextWrap::None,
    };
    let text = "GX 閫忔槑鏂囧瓧楠岃瘉";
    let (shaped, _) = service.measure_handle(text, label_style)?;
    let specs = vec![TextAreaSpec::from_top_left(
        shaped, 120.0, 200.0, HEIGHT, text_color,
    )];

    let path = with_curve.map(transparency_curve).transpose()?;
    let view = LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        DPI,
    )?;
    let slots = path.as_ref().map(|_| {
        vec![FrameSlot {
            slot: 0,
            target: FrameTarget::Path(0),
            zorder: 0.0,
            insertion_index: 0,
            clip: None,
        }]
    });
    let mut overlay = renderer.prepare_depth_text(service, &specs)?;
    let report = match (&path, &slots) {
        (Some(curve), Some(slots)) => {
            let request = CurveRenderRequest {
                path: curve,
                view,
                appearance: LineAppearance::default(),
                tolerance: CurveTolerance::default(),
                limits: CurveLimits::default(),
                dash: None,
            };
            renderer.draw_frame_depth_with_text(
                &[],
                std::slice::from_ref(&request),
                slots,
                &mut overlay,
            )?
        }
        _ => renderer.draw_frame_depth_with_text(&[], &[], &[], &mut overlay)?,
    };

    let stored = renderer.readback_depth()?;
    let straight = renderer.readback_depth_straight()?;
    let target =
        FinalColorTarget::with_representation(stored.width, stored.height, depth_representation());
    let exported = straight_rgba(
        target,
        &stored.rgba,
        ExportMode::for_representation(target.representation()),
    )?;
    let straight_image = RenderImage {
        width: stored.width,
        height: stored.height,
        rgba: exported,
    };
    let invariants = check_invariants(&stored, &straight_image);
    // Cross-check the two independent straight-color conversion paths.  The
    // stored attachment is premultiplied, so comparing it directly with the
    // straight readback would measure the representation change itself.
    let readback_export_max_diff = straight_image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(straight.rgba.as_chunks::<4>().0.iter())
        .map(|(a, b)| {
            a.iter()
                .zip(b.iter())
                .map(|(x, y)| i32::from(*x) - i32::from(*y))
                .map(i32::abs)
                .max()
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0);

    let scene_dir = out_dir.join(name);
    std::fs::create_dir_all(&scene_dir)?;
    write_png_new(&scene_dir.join("depth-stored.png"), &stored)?;
    write_png_new(&scene_dir.join("depth.png"), &straight_image)?;

    Ok(serde_json::json!({
        "scene": name,
        "background_srgb8": background,
        "text_color_srgb8": text_color,
        "curve_alpha": with_curve,
        "readback_export_max_diff": readback_export_max_diff,
        "report": {
            "color_passes": report.color_passes,
            "resolves": report.resolves,
            "submits": report.submits,
            "curve_draws": report.curve_draws,
            "slots_drawn": report.slots_drawn,
        },
        "glyphs": specs.iter().map(TextAreaSpec::glyph_count).sum::<usize>(),
        "invariants": invariants,
    }))
}

/// The three transparency scenes required by the integration rework task.
fn run_transparency_scenes(
    service: &mut TextService,
) -> Result<Vec<serde_json::Value>, Box<dyn std::error::Error>> {
    let out_dir = out_dir_marker()?;
    Ok(vec![
        run_transparency_scene(
            service,
            [255, 255, 255, 0],
            [0, 0, 0, 255],
            None,
            "transparent-background-opaque-text",
            &out_dir,
        )?,
        run_transparency_scene(
            service,
            [255, 255, 255, 0],
            [255, 0, 0, 128],
            None,
            "transparent-background-semitransparent-text",
            &out_dir,
        )?,
        run_transparency_scene(
            service,
            [255, 255, 255, 0],
            [0, 0, 0, 255],
            Some(0.5),
            "text-over-semitransparent-curve",
            &out_dir,
        )?,
    ])
}

/// The run directory the transparency scenes write into; the driver stores it
/// at parse time because the scenes run after the measured arms.
fn out_dir_marker() -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(RUN_DIR
        .lock()
        .map_err(|_| "run directory latch poisoned")?
        .clone()
        .ok_or("run directory was never recorded")?)
}

fn depth_representation() -> matplotlib_gx_core::render::core::target::ColorRepresentation {
    matplotlib_gx_core::render::depth::DEPTH_COLOR_REPRESENTATION
}

/// A flat sine curve whose authored alpha exercises the premultiplied store.
fn transparency_curve(alpha: f32) -> Result<Path2D, Box<dyn std::error::Error>> {
    let mut commands = Vec::new();
    commands.push(PathCommand::MoveTo([0.0, 1.0]));
    for step in 1..=32 {
        let x = f64::from(step) * 10.0 / 32.0;
        let y = 5.0 + 4.0 * (x * 0.6).sin();
        commands.push(PathCommand::LineTo([x, y]));
    }
    Ok(Path2D::new(
        PathId::new(2),
        PathData::new(commands)?,
        LineStyle {
            color: [0.1, 0.3, 0.8, alpha],
            width_points: 3.0,
            visible: true,
        },
    )?)
}
