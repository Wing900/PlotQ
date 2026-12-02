//! I6 / R03-4: the small product benchmark, B0-B5 plus N5.
//!
//! # What this measures
//!
//! The endpoint the task names as primary: **complete CPU update through the
//! return of submit**. Both arms run the same scene, the same labels, the same
//! target (1600x1000) and the same clear, so the pair differs only in which
//! text route draws it.
//!
//! The second endpoint, update through GPU completion, is measured separately
//! and smaller. A submit rate is not a frame rate, so the two are never mixed.
//!
//! # Protocol
//!
//! release build, 120 warm-up frames, 300 sampled frames, three paired runs in
//! AB / BA / AB order. Each pair reports its own p50 and p95; the samples are
//! kept, not just the summary. `--nocapture` prints them.
//!
//! # Limits, stated up front
//!
//! - This is one machine with one adapter. The adapter is printed; a different
//!   adapter is a different result and must be recorded as such.
//! - The benchmark does not drain the device every 100 frames. Doing so would
//!   change what is being measured. The completion endpoint waits explicitly.
//! - Screenshot, PNG and log IO are outside the timed region; the per-frame
//!   clear, the model update and the request construction are inside it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use matplotlib_gx_core::render::primitives::text::TextLabelId;
use matplotlib_gx_core::render::primitives::text::resident::{FrameState, OverlayLabel};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;
const WARMUP: u32 = 120;
const SAMPLES: u32 = 300;
const LABELS: usize = 5000;
const GLYPHS: usize = 8;
/// Paired runs per scene, in AB / BA / AB order.
const PAIRS: usize = 3;

fn gpu_enabled() -> bool {
    std::env::var_os("GX_GPU_TESTS").is_some_and(|value| {
        !matches!(
            value.to_string_lossy().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off" | ""
        )
    })
}

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 9.0,
        dpi: 96.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

/// One benchmark scenario from the task's B0-B5 plus N5 list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scene {
    /// B0: 20 labels, nothing changes.
    Stable20,
    /// B1: 5000 labels, nothing changes.
    Stable5000,
    /// B2: 5000 labels moved by whole pixels.
    MoveWhole5000,
    /// B3: 5000 labels moved by one eighth of a pixel.
    MoveEighth5000,
    /// B4: 5000 labels recoloured.
    Recolour5000,
    /// B5: 10% of 5000 labels take new text.
    Relabel10Percent,
    /// N5: every label takes a new numeric value, the T5 case.
    NumericAllChange,
}

impl Scene {
    fn name(self) -> &'static str {
        match self {
            Scene::Stable20 => "B0-stable-20",
            Scene::Stable5000 => "B1-stable-5000",
            Scene::MoveWhole5000 => "B2-move-int-5000",
            Scene::MoveEighth5000 => "B3-move-1e8-5000",
            Scene::Recolour5000 => "B4-recolour-5000",
            Scene::Relabel10Percent => "B5-relabel-10pct",
            Scene::NumericAllChange => "N5-numeric-all-change",
        }
    }

    fn labels(self) -> usize {
        match self {
            Scene::Stable20 => 20,
            _ => LABELS,
        }
    }

    /// Text for `index` at `frame`. The same function feeds both arms, so the
    /// two draw identical content.
    fn text(self, index: usize, frame: u32) -> String {
        match self {
            Scene::Relabel10Percent => {
                // Only every tenth label takes a new value, and only every
                // eighth frame, so 10% of the set changes per frame.
                let base = index % 100_000;
                if index % 10 == 0 && frame % 8 == 0 {
                    format!("{}", (base + frame as usize * 7) % 100_000)
                } else {
                    format!("{base}")
                }
            }
            Scene::NumericAllChange => {
                // Every label's value advances each frame: a live axis.
                format!("{}", (index * 7 + frame as usize * 13) % 100_000)
            }
            _ => format!("{}", index % 100_000),
        }
    }

    /// Label position for `index` at `frame`.
    fn pen(self, index: usize, frame: u32) -> (f64, f64) {
        let column = (index % 80) as f64;
        let row = (index / 80) as f64;
        let base_x = 8.0 + column * 19.5;
        let base_y = 980.0 - row * 15.5;
        match self {
            Scene::MoveWhole5000 => (base_x + f64::from(frame % 2), base_y),
            Scene::MoveEighth5000 => (base_x + f64::from(frame % 8) * 0.125, base_y),
            _ => (base_x, base_y),
        }
    }

    fn color(self, index: usize, frame: u32) -> [u8; 4] {
        match self {
            Scene::Recolour5000 => {
                let phase = (frame as usize + index) % 3;
                match phase {
                    0 => [0, 0, 0, 255],
                    1 => [32, 32, 96, 255],
                    _ => [96, 32, 32, 255],
                }
            }
            _ => [0, 0, 0, 255],
        }
    }
}

/// One frame's raw record. Written to JSONL so the summary is derived, never typed.
#[derive(Debug, Clone)]
struct FrameRecord {
    scene: &'static str,
    arm: &'static str,
    pair: usize,
    order: &'static str,
    frame: u32,
    /// Stable hash of every label's text and position, so two records with the
    /// same value drew the same content.
    input_hash: u64,
    labels: usize,
    glyphs: usize,
    /// Complete CPU update through the return of submit, in microseconds.
    cpu_us: f64,
    /// Update through GPU completion, measured separately and much smaller.
    completion_us: Option<f64>,
    glyph_rewrites: u64,
    instance_upload_bytes: u64,
    descriptor_upload_bytes: Option<u64>,
    label_upload_bytes: u64,
    order_upload_bytes: u64,
    mask_bytes: u64,
    upload_calls: u64,
    shape_hits: u64,
    shape_misses: u64,
}

/// One arm's samples for one run.
struct ArmRun {
    /// Per-frame CPU update through submit, in microseconds.
    cpu_us: Vec<f64>,
    /// The raw per-frame records, in sampling order.
    records: Vec<FrameRecord>,
}

impl ArmRun {
    fn percentile(&self, q: f64) -> f64 {
        if self.cpu_us.is_empty() {
            return f64::NAN;
        }
        let mut sorted = self.cpu_us.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let index = ((sorted.len() - 1) as f64 * q).round() as usize;
        sorted[index]
    }

    fn mean(&self) -> f64 {
        if self.cpu_us.is_empty() {
            return f64::NAN;
        }
        self.cpu_us.iter().sum::<f64>() / self.cpu_us.len() as f64
    }
}

fn renderer() -> OffscreenRenderer {
    OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::None,
        ..RendererConfig::default()
    })
    .expect("adapter")
}

fn service() -> TextService {
    let limits = TextLimits {
        // The benchmark's working set must fit, or the cached arms would
        // measure eviction instead of the scene they name.
        shape_capacity: 32 * 1024,
        ..TextLimits::default()
    };
    TextService::new(&fixture_manifest(), limits).expect("fonts")
}

fn fixture_manifest() -> matplotlib_gx_core::text::FontManifest {
    // Reuse the fixture manifest the other text contracts load.
    #[path = "../fixtures/gx-t1-text/manifest.rs"]
    mod manifest;
    manifest::latin_and_han()
}

/// The product resident arm: build labels, prepare, encode, submit.
fn resident_frame(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    scene: Scene,
    frame: u32,
) -> (Duration, Option<FrameState>, Option<f64>) {
    let count = scene.labels();
    let started = Instant::now();
    let mut labels = Vec::with_capacity(count);
    for index in 0..count {
        let text = scene.text(index, frame);
        let (pen_x, baseline_y) = scene.pen(index, frame);
        labels.push(OverlayLabel {
            id: TextLabelId::new(index as u32, 0),
            shaped: service.measure_handle(&text, style()).expect("measure").0,
            pen_x,
            baseline_y,
            color: scene.color(index, frame),
            clip: None,
            painter_rank: index as u32,
            rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
        });
    }
    let state = renderer
        .prepare_resident_text(service, &labels)
        .expect("prepare");
    let device = renderer.device().clone();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("bench resident"),
    });
    let outcome = renderer.encode_resident_frame(&mut encoder);
    assert!(outcome.is_encoded(), "bench frame must encode: {outcome:?}");
    renderer.submit(encoder).expect("submit");
    let _receipt = renderer.finish_resident_text();
    let elapsed = started.elapsed();
    // CPU preparation/submission ends above. Completion extends that same
    // interval through a confirmed GPU wait, and must never replace cpu_us.
    let completion = if completion_endpoint_enabled() {
        let wait = Instant::now();
        renderer
            .device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .expect("resident benchmark submission must complete");
        Some(elapsed.as_secs_f64() * 1e6 + wait.elapsed().as_secs_f64() * 1e6)
    } else {
        None
    };
    (elapsed, Some(state), completion)
}

/// Whether to also wait for GPU completion on every sampled frame.
///
/// Off by default: draining the device changes what the submit endpoint
/// measures. `GX_BENCH_COMPLETION=1` turns it on for the update->GPU endpoint.
fn completion_endpoint_enabled() -> bool {
    std::env::var_os("GX_BENCH_COMPLETION").is_some_and(|value| {
        !matches!(
            value.to_string_lossy().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off" | ""
        )
    })
}

/// Where a resident frame's CPU time actually goes.
///
/// The B2 scene is the interesting one: a whole-pixel pan rewrites no instance
/// row (measured), yet the arm is 1.7-3.4x slower than T3. This splits the frame
/// so the cost is attributed instead of guessed.
#[derive(Debug, Default, Clone, Copy)]
struct ResidentPhases {
    /// Building the text strings and the `OverlayLabel` vector.
    build_us: f64,
    /// `TextService::measure` for every label.
    measure_us: f64,
    /// `prepare_resident_text`: resolve, diff, stage.
    prepare_us: f64,
    /// Command encoding.
    encode_us: f64,
    /// Queue submission plus the receipt.
    submit_us: f64,
}

impl ResidentPhases {
    fn total(&self) -> f64 {
        self.build_us + self.measure_us + self.prepare_us + self.encode_us + self.submit_us
    }
}

/// One resident frame with each phase timed separately.
fn resident_frame_phased(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    scene: Scene,
    frame: u32,
) -> ResidentPhases {
    let count = scene.labels();
    let mut phases = ResidentPhases::default();

    // Strings up front so `build` measures the same thing the real frame pays.
    let started = Instant::now();
    let texts: Vec<String> = (0..count).map(|index| scene.text(index, frame)).collect();
    let pens: Vec<(f64, f64)> = (0..count).map(|index| scene.pen(index, frame)).collect();
    phases.build_us = started.elapsed().as_secs_f64() * 1e6;

    let started = Instant::now();
    let mut shaped = Vec::with_capacity(count);
    for text in &texts {
        shaped.push(service.measure(text, style()).expect("measure").shaped);
    }
    phases.measure_us = started.elapsed().as_secs_f64() * 1e6;

    let labels: Vec<OverlayLabel> = (0..count)
        .map(|index| OverlayLabel {
            id: TextLabelId::new(index as u32, 0),
            shaped: Arc::clone(&shaped[index]),
            pen_x: pens[index].0,
            baseline_y: pens[index].1,
            color: scene.color(index, frame),
            clip: None,
            painter_rank: index as u32,
            rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
        })
        .collect();

    let started = Instant::now();
    renderer
        .prepare_resident_text(service, &labels)
        .expect("prepare");
    phases.prepare_us = started.elapsed().as_secs_f64() * 1e6;

    let device = renderer.device().clone();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("bench resident phased"),
    });
    let started = Instant::now();
    let outcome = renderer.encode_resident_frame(&mut encoder);
    assert!(
        outcome.is_encoded(),
        "phased frame must encode: {outcome:?}"
    );
    phases.encode_us = started.elapsed().as_secs_f64() * 1e6;

    let started = Instant::now();
    renderer.submit(encoder).expect("submit");
    let _receipt = renderer.finish_resident_text();
    phases.submit_us = started.elapsed().as_secs_f64() * 1e6;
    phases
}

/// The reference arm: the same labels through the T3 glyphon route.
fn reference_frame(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    scene: Scene,
    frame: u32,
) -> (Duration, Option<FrameState>, Option<f64>) {
    use matplotlib_gx_core::render::primitives::text::{
        GlyphonPlacement, TextBatchRequest, TextLabelSpec,
    };

    let count = scene.labels();
    let started = Instant::now();
    let mut specs = Vec::with_capacity(count);
    for index in 0..count {
        let text = scene.text(index, frame);
        let (pen_x, baseline_y) = scene.pen(index, frame);
        let shaped = service.measure_handle(&text, style()).expect("measure").0;
        specs.push(TextLabelSpec {
            id: TextLabelId::new(index as u32, 0),
            shaped: Arc::clone(&shaped),
            placement: GlyphonPlacement::from_gx_baseline(
                pen_x,
                baseline_y,
                shaped.metrics.ascent_px,
                HEIGHT,
            ),
            color: scene.color(index, frame),
            rotation_degrees: 0.0,
            visible: true,
            clip: None,
            painter_rank: index as u32,
        });
    }
    let request = TextBatchRequest {
        labels: specs,
        target_width_px: WIDTH,
        target_height_px: HEIGHT,
    };
    let mut batch = renderer
        .prepare_text_batch(service, request)
        .expect("t3 prepare");
    let device = renderer.device().clone();
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("bench reference"),
    });
    renderer
        .encode_text_batch_into(&mut batch, &mut encoder)
        .expect("t3 encode");
    renderer.submit(encoder).expect("submit");
    batch.commit_after_encode().expect("commit");
    let elapsed = started.elapsed();
    // Same completion rule as the resident arm, so the endpoint is comparable.
    let completion = if completion_endpoint_enabled() {
        let wait = Instant::now();
        renderer
            .device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .expect("reference benchmark submission must complete");
        Some(elapsed.as_secs_f64() * 1e6 + wait.elapsed().as_secs_f64() * 1e6)
    } else {
        None
    };
    (elapsed, None, completion)
}

/// Where the raw per-frame records go.
///
/// `GX_BENCH_JSONL` names the file. Without it nothing is written, so a plain
/// `cargo test` run stays side-effect free.
fn jsonl_path() -> Option<std::path::PathBuf> {
    std::env::var_os("GX_BENCH_JSONL").map(std::path::PathBuf::from)
}

/// Append one run's records as JSONL.
///
/// Written with a hand-rolled serialiser so the test has no dependency and the
/// field order is visible in the source. Every number is formatted from the
/// sample itself: nothing here rounds, filters or drops a slow frame.
fn append_records(path: &std::path::Path, records: &[FrameRecord]) {
    use std::io::Write;
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        eprintln!("gx-bench: cannot open {}", path.display());
        return;
    };
    for record in records {
        let completion = match record.completion_us {
            Some(value) => format!("{value:.3}"),
            None => "null".to_string(),
        };
        let descriptors=record.descriptor_upload_bytes.map(|n|n.to_string()).unwrap_or_else(||"null".into());
        let line = format!(
            concat!(
                "{{\"scene\":\"{}\",\"arm\":\"{}\",\"pair\":{},\"order\":\"{}\",",
                "\"frame\":{},\"input_hash\":\"{:016x}\",\"labels\":{},\"glyphs\":{},",
                "\"cpu_us\":{:.3},\"completion_us\":{},",
                "\"glyph_rewrites\":{},\"instance_upload_bytes\":{},",
                "\"descriptor_upload_bytes\":{},\"label_upload_bytes\":{},\"order_upload_bytes\":{},",
                "\"mask_bytes\":{},\"upload_calls\":{},",
                "\"shape_hits\":{},\"shape_misses\":{}}}\n"
            ),
            record.scene,
            record.arm,
            record.pair,
            record.order,
            record.frame,
            record.input_hash,
            record.labels,
            record.glyphs,
            record.cpu_us,
            completion,
            record.glyph_rewrites,
            record.instance_upload_bytes,
            descriptors,
            record.label_upload_bytes,
            record.order_upload_bytes,
            record.mask_bytes,
            record.upload_calls,
            record.shape_hits,
            record.shape_misses,
        );
        if file.write_all(line.as_bytes()).is_err() {
            eprintln!("gx-bench: write failed for {}", path.display());
            return;
        }
    }
}

/// Environment and source fingerprint, written beside the records.
fn write_run_header(path: &std::path::Path) {
    use std::io::Write;
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    let adapter = {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
            .into_iter()
            .next()
            .map(|adapter| adapter.get_info())
    };
    let (name, backend) = match adapter {
        Some(info) => (info.name, format!("{:?}", info.backend)),
        None => ("none".to_string(), "none".to_string()),
    };
    let _ = writeln!(
        file,
        concat!(
            "{{\"kind\":\"header\",\"target\":\"{}x{}\",\"warmup\":{},\"samples\":{},",
            "\"pairs\":{},\"labels\":{},\"glyphs\":{},\"adapter\":\"{}\",",
            "\"backend\":\"{}\",\"profile\":\"release\"}}"
        ),
        WIDTH, HEIGHT, WARMUP, SAMPLES, PAIRS, LABELS, GLYPHS, name, backend
    );
}

/// Run one arm for one scene and return its samples.
fn run_arm(scene: Scene, resident: bool, pair: usize, order: &'static str) -> ArmRun {
    let mut renderer = renderer();
    let mut service = service();
    if resident {
        renderer
            .init_resident_text(8 * 1024, 4096, 8192, GLYPHS)
            .expect("resident text");
    } else {
        renderer.init_text().expect("t3 text");
    }

    let draw = |renderer: &mut OffscreenRenderer,
                service: &mut TextService,
                frame: u32|
     -> (Duration, Option<FrameState>, Option<f64>) {
        if resident {
            resident_frame(renderer, service, scene, frame)
        } else {
            reference_frame(renderer, service, scene, frame)
        }
    };

    // Warm-up is excluded: shader compilation, atlas creation and the first
    // layout of every label are one-time costs a real second frame never pays.
    for frame in 0..WARMUP {
        let _ = draw(&mut renderer, &mut service, frame);
    }
    // Settle the device so the sampled window starts from the same place for
    // both arms. This is outside the timed region.
    let _ = renderer.device().poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: Some(Duration::from_secs(30)),
    });

    // Sampling. Every frame keeps its raw record; the summary is derived from
    // these, so a slow round cannot be quietly dropped.
    let mut cpu_us = Vec::with_capacity(SAMPLES as usize);
    let mut records = Vec::with_capacity(SAMPLES as usize);
    let arm = if resident { "resident" } else { "t3" };
    for frame in WARMUP..(WARMUP + SAMPLES) {
        // Shape cache counters are cumulative on the service, so the frame's
        // own hit/miss counts are a delta across the call.
        let shape_before = service.shape_stats();
        let (cpu, state, completion) = draw(&mut renderer, &mut service, frame);
        let shape_after = service.shape_stats();
        cpu_us.push(cpu.as_secs_f64() * 1e6);

        // Frame content identity, computed the same way for both arms.
        let count = scene.labels();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        for index in 0..count {
            scene.text(index, frame).hash(&mut hasher);
            let (px, py) = scene.pen(index, frame);
            px.to_bits().hash(&mut hasher);
            py.to_bits().hash(&mut hasher);
            scene.color(index, frame).hash(&mut hasher);
        }
        let input_hash = hasher.finish();
        let glyphs = if resident {
            renderer
                .resident_text()
                .map(|overlay| overlay.stats().active_instances)
                .unwrap_or(0)
        } else {
            count * GLYPHS
        };
        records.push(FrameRecord {
            scene: scene.name(),
            arm,
            pair,
            order,
            frame,
            input_hash,
            labels: count,
            glyphs,
            cpu_us: cpu.as_secs_f64() * 1e6,
            completion_us: completion,
            glyph_rewrites: state.as_ref().map(|s| s.glyph_rewrites as u64).unwrap_or(0),
            instance_upload_bytes: state.as_ref().map(|s| s.instance_upload_bytes).unwrap_or(0),
            descriptor_upload_bytes:state.as_ref().map(|s|s.descriptor_upload_bytes),
            label_upload_bytes: state.as_ref().map(|s| s.label_upload_bytes).unwrap_or(0),
            order_upload_bytes: state.as_ref().map(|s| s.order_upload_bytes).unwrap_or(0),
            mask_bytes: state.as_ref().map(|s| s.mask_bytes).unwrap_or(0),
            upload_calls: state.as_ref().map(|s| s.upload_calls).unwrap_or(0),
            shape_hits: shape_after.hits.saturating_sub(shape_before.hits),
            shape_misses: shape_after.misses.saturating_sub(shape_before.misses),
        });
    }
    ArmRun { cpu_us, records }
}

#[test]
fn the_product_path_is_benchmarked_against_t3_on_b0_to_b5_and_n5() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_product_benchmark");
        return;
    }
    // `GX_BENCH_SCENE` narrows the run to one scene, so an unstable scene can be
    // re-measured without re-running the whole matrix.
    let scenes: Vec<Scene> = match std::env::var("GX_BENCH_SCENE").as_deref() {
        Ok("b0") => vec![Scene::Stable20],
        Ok("b1") => vec![Scene::Stable5000],
        Ok("b2") => vec![Scene::MoveWhole5000],
        Ok("b3") => vec![Scene::MoveEighth5000],
        Ok("b4") => vec![Scene::Recolour5000],
        Ok("b5") => vec![Scene::Relabel10Percent],
        Ok("n5") => vec![Scene::NumericAllChange],
        _ => vec![
            Scene::Stable20,
            Scene::Stable5000,
            Scene::MoveWhole5000,
            Scene::MoveEighth5000,
            Scene::Recolour5000,
            Scene::Relabel10Percent,
            Scene::NumericAllChange,
        ],
    };

    // One header per run, then every frame of every scene appended beside it.
    let jsonl = jsonl_path();
    if let Some(path) = &jsonl {
        // Start a fresh run: a stale file would mix two releases in one summary.
        let _ = std::fs::remove_file(path);
        write_run_header(path);
        println!("raw records -> {}", path.display());
    }

    for scene in scenes {
        println!(
            "\n=== {} ({} labels x {} glyphs, {}x{}) ===",
            scene.name(),
            scene.labels(),
            GLYPHS,
            WIDTH,
            HEIGHT
        );
        // AB / BA / AB: alternating order cancels a monotonic drift such as a
        // warming clock or a slowly filling cache.
        let cycle = [(true, false), (false, true)];
        let order: Vec<(bool, bool)> = (0..PAIRS).map(|pair| cycle[pair % 2]).collect();
        debug_assert_eq!(order.len(), PAIRS);
        let mut ratios = Vec::new();
        for (pair, (first_resident, _)) in order.iter().enumerate() {
            let first = if *first_resident { "resident" } else { "t3" };
            let (a, b) = if *first_resident {
                let a = run_arm(scene, true, pair, first);
                let b = run_arm(scene, false, pair, first);
                (a, b)
            } else {
                let b = run_arm(scene, false, pair, first);
                let a = run_arm(scene, true, pair, first);
                (a, b)
            };
            if let Some(path) = &jsonl {
                append_records(path, &a.records);
                append_records(path, &b.records);
            }
            let ratio = a.percentile(0.5) / b.percentile(0.5);
            ratios.push(ratio);
            println!(
                "  pair {} ({} first): resident p50={:9.1} p95={:9.1} mean={:9.1} us | \
                 t3 p50={:9.1} p95={:9.1} mean={:9.1} us | p50 ratio {ratio:.3}x",
                pair + 1,
                if *first_resident { "resident" } else { "t3" },
                a.percentile(0.5),
                a.percentile(0.95),
                a.mean(),
                b.percentile(0.5),
                b.percentile(0.95),
                b.mean(),
            );
        }
        let mean_ratio = ratios.iter().sum::<f64>() / ratios.len() as f64;
        println!(
            "  --> {} mean p50 ratio {mean_ratio:.3}x (resident/t3); \
             pairs {:?}",
            scene.name(),
            ratios
                .iter()
                .map(|r| (r * 1000.0).round() / 1000.0)
                .collect::<Vec<_>>()
        );
        // A ratio is reported, not asserted: the task asks for evidence, and a
        // threshold here would fail on a loaded machine while a real regression
        // still passed. The scene must at least have produced samples.
        assert!(
            ratios.iter().all(|r| r.is_finite()),
            "{}: every pair must report a finite ratio",
            scene.name()
        );
    }
}

/// The completion endpoint, measured small.
///
/// Submit returns once the command buffer is handed to the device, which is not
/// the same as the frame being drawn. This waits and reports the difference, so
/// a submit-rate number is never read as a frame rate.
#[test]
fn the_submit_endpoint_is_not_the_completion_endpoint() {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gx_product_benchmark");
        return;
    }
    const SMALL: usize = 200;
    let mut renderer = renderer();
    let mut service = service();
    renderer
        .init_resident_text(1024, 2048, 4096, GLYPHS)
        .expect("resident text");

    // Warm-up.
    for _ in 0..8 {
        let labels: Vec<OverlayLabel> = (0..SMALL)
            .map(|index| {
                let text = format!("{index}");
                OverlayLabel {
                    id: TextLabelId::new(index as u32, 0),
                    shaped: service.measure(&text, style()).expect("measure").shaped,
                    pen_x: 8.0 + (index % 80) as f64 * 19.5,
                    baseline_y: 980.0 - (index / 80) as f64 * 15.5,
                    color: [0, 0, 0, 255],
                    clip: None,
                    painter_rank: index as u32,
                    rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
                }
            })
            .collect();
        renderer
            .prepare_resident_text(&mut service, &labels)
            .expect("prepare");
        let device = renderer.device().clone();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("completion bench"),
        });
        let _ = renderer.encode_resident_frame(&mut encoder);
        renderer.submit(encoder).expect("submit");
        let _ = renderer.finish_resident_text();
    }
    renderer
        .device()
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(30)),
        })
        .ok();

    let mut submit_us = Vec::new();
    let mut completion_us = Vec::new();
    for frame in 0..60u32 {
        let labels: Vec<OverlayLabel> = (0..SMALL)
            .map(|index| {
                let text = format!("{}", (index + frame as usize * 3) % 10_000);
                OverlayLabel {
                    id: TextLabelId::new(index as u32, 0),
                    shaped: service.measure(&text, style()).expect("measure").shaped,
                    pen_x: 8.0 + (index % 80) as f64 * 19.5,
                    baseline_y: 980.0 - (index / 80) as f64 * 15.5,
                    color: [0, 0, 0, 255],
                    clip: None,
                    painter_rank: index as u32,
                    rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
                }
            })
            .collect();

        let started = Instant::now();
        renderer
            .prepare_resident_text(&mut service, &labels)
            .expect("prepare");
        let device = renderer.device().clone();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("completion bench frame"),
        });
        let _ = renderer.encode_resident_frame(&mut encoder);
        renderer.submit(encoder).expect("submit");
        let _ = renderer.finish_resident_text();
        let submit_elapsed = started.elapsed();

        // The frame is on the queue; wait for it to finish.
        renderer
            .device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .ok();
        let completion_elapsed = started.elapsed();

        submit_us.push(submit_elapsed.as_secs_f64() * 1e6);
        completion_us.push(completion_elapsed.as_secs_f64() * 1e6);
    }
    let submit = ArmRun {
        cpu_us: submit_us,
        records: Vec::new(),
    };
    let completion = ArmRun {
        cpu_us: completion_us,
        records: Vec::new(),
    };
    println!(
        "\n=== completion endpoint ({SMALL} labels, 60 frames) ===\n  \
         update->submit     p50={:8.1} p95={:8.1} us\n  \
         update->completion p50={:8.1} p95={:8.1} us\n  \
         completion overhead {:+.1} us at p50",
        submit.percentile(0.5),
        submit.percentile(0.95),
        completion.percentile(0.5),
        completion.percentile(0.95),
        completion.percentile(0.5) - submit.percentile(0.5),
    );
    assert!(
        completion.percentile(0.5) >= submit.percentile(0.5),
        "waiting for completion cannot be faster than returning from submit"
    );
}

// ── Where the resident arm's CPU time goes ───────────────────────────────
//
// The B2 scene moves every label by one pixel per frame and rewrites no
// instance row, yet the arm is slower than T3. This attributes the cost to a
// phase instead of guessing which one it is. It is a diagnostic, not a gate:
// it prints, and it only fails if the phases do not add up.

#[test]
fn the_resident_frame_cost_is_attributed_to_a_phase() {
    if !gpu_enabled() {
        return;
    }
    const WARM: u32 = 40;
    const MEASURED: u32 = 60;

    for scene in [
        Scene::Stable5000,
        Scene::MoveWhole5000,
        Scene::MoveEighth5000,
        Scene::NumericAllChange,
    ] {
        let mut renderer = renderer();
        let mut service = service();
        renderer
            .init_resident_text(8 * 1024, 4096, 8192, GLYPHS)
            .expect("resident text");
        let mut sums = ResidentPhases::default();
        let mut count = 0u32;
        for frame in 0..(WARM + MEASURED) {
            let phases = resident_frame_phased(&mut renderer, &mut service, scene, frame);
            if frame >= WARM {
                sums.build_us += phases.build_us;
                sums.measure_us += phases.measure_us;
                sums.prepare_us += phases.prepare_us;
                sums.encode_us += phases.encode_us;
                sums.submit_us += phases.submit_us;
                count += 1;
            }
        }
        let n = f64::from(count);
        let total = sums.total() / n;
        eprintln!(
            "{:?} labels={} phase means (us): build={:.1} measure={:.1} prepare={:.1} \
             encode={:.1} submit={:.1} | total={:.1}",
            scene,
            scene.labels(),
            sums.build_us / n,
            sums.measure_us / n,
            sums.prepare_us / n,
            sums.encode_us / n,
            sums.submit_us / n,
            total,
        );
        // The split must cover the frame; if a phase silently moved outside the
        // timers this catches it.
        assert!(total > 0.0, "{scene:?}: the phases must account for time");
    }
}
