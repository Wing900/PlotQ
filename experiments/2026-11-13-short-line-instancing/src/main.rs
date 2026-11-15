//! Single-owner short-line instancing experiment driver.
//!
//! Four arms share one frozen input, one target size and one timing endpoint:
//!
//! - `c0`        product ordered MSAA depth route with the shared line arena;
//! - `c0-opaque` product opaque ordered route without depth and without arena;
//! - `e1`        instanced route, one batch per supported artist;
//! - `e2`        instanced route, clip-merged batches.
//!
//! `e1` and `e2` differ only in batch granularity, so the pair isolates
//! batching and binding cost from the shader and upload work both share.
//!
//! Three evidence modes sit outside the timing loop:
//!
//! - `--capture-states` renders `state-a`, `state-b` and `state-a2` after the
//!   measured frames and records all three images, so a two-state input can be
//!   checked for determinism and for control/candidate agreement per state;
//! - `--lifecycle` replays a fixed grow/shrink/resize/abandon/reject/double
//!   submit sequence and records the resource counters at every step;
//! - `--verify` writes the final frame as `.rgba` and `.png`.
//!
//! A frame that the route refuses records `status = "rejected"` and writes no
//! image. A refused artist is never dropped from a frame that still reports
//! success.

mod batch;
mod descriptors;
mod metrics;
mod pipeline;
mod png;
mod renderer;
mod workload;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate, Revision};
use matplotlib_gx_core::render::RenderImage as ProductImage;
use matplotlib_gx_core::render::primitives::stroke::{
    LineAppearance, LineCap, LineError, LineInstancing, LineJoin, LinePreparer, LineRenderRequest,
    LineView, PrepareLimits,
};
use matplotlib_gx_core::render::{
    Antialiasing, DepthFrameReport, OffscreenRenderer, RenderError, RendererConfig, RendererInfo,
    StorageStrategy,
};
use matplotlib_gx_core::render::core::memory::upload::{UploadSource, UploadTraceEntry};
use serde::Serialize;

use batch::{
    Batch, Command as PaintCommand, RANK_LIMIT, Slot, SlotClass, Support, plan_commands, support_of,
};
use descriptors::InstanceDescriptor;
use metrics::{
    CounterSource, EXPERIMENT_COUNTER_SOURCES, FrameCounters, FrameTiming, PRODUCT_COUNTER_SOURCES,
    TimingSemantics,
};
use renderer::{
    COLOR_FORMAT, DEPTH_FORMAT, ExperimentRenderer, RenderImage as ExperimentImage, SAMPLE_COUNT,
    scissor_for,
};
use workload::{Artist, Mode, Scene, Semantic};

const SCHEMA: &str = "gx.short-line-instancing.result/1";
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// One measured route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arm {
    /// Product ordered MSAA depth route, shared arena enabled.
    C0,
    /// Product ordered MSAA depth route with the short-line instancing fast path on.
    C0Instanced,
    /// Product opaque ordered route, no depth route, no arena.
    C0Opaque,
    /// Instanced route, one batch per supported artist.
    E1,
    /// Instanced route, clip-merged batches.
    E2,
}

impl Arm {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "c0" => Ok(Self::C0),
            "c0-instanced" => Ok(Self::C0Instanced),
            "c0-opaque" => Ok(Self::C0Opaque),
            "e1" => Ok(Self::E1),
            "e2" => Ok(Self::E2),
            other => Err(format!(
                "unknown arm `{other}`; expected c0, c0-instanced, c0-opaque, e1 or e2"
            )),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::C0 => "c0",
            Self::C0Instanced => "c0-instanced",
            Self::C0Opaque => "c0-opaque",
            Self::E1 => "e1",
            Self::E2 => "e2",
        }
    }

    fn is_product(self) -> bool {
        matches!(self, Self::C0 | Self::C0Instanced | Self::C0Opaque)
    }
}

/// Parsed command line.
enum Invocation {
    /// Print scene ids and arm labels.
    List,
    /// Run one arm over one scene or every scene.
    Run(RunArgs),
}

/// One run configuration.
struct RunArgs {
    scene: Option<String>,
    arm: Arm,
    out: PathBuf,
    warmup: usize,
    frames: usize,
    verify: bool,
    gpu_timestamps: bool,
    capture_states: bool,
    lifecycle: bool,
    round: u32,
    all: bool,
    /// Record a separate diagnostic frame after measurement and image capture.
    trace: bool,
}

/// What the frame does after encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameAction {
    /// Encode, submit and wait. The measured path.
    Run,
    /// Encode and finish, then drop the command buffer without submitting.
    Abandon,
    /// Encode, submit and skip the wait. The next step waits for both.
    SubmitNoWait,
}

/// Why one frame did not produce a measurement.
enum FrameFailure {
    /// The route refuses this frame; record it as a support-range fact.
    Rejected(String),
    /// The route failed; stop the run.
    Failed(String),
}

/// One captured frame, independent of which crate produced it.
#[derive(Clone)]
struct ImageData {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl From<ProductImage> for ImageData {
    fn from(image: ProductImage) -> Self {
        Self {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
        }
    }
}

impl From<ExperimentImage> for ImageData {
    fn from(image: ExperimentImage) -> Self {
        Self {
            width: image.width,
            height: image.height,
            rgba: image.rgba,
        }
    }
}

/// One labelled image captured outside the timing loop.
struct StateImage {
    label: &'static str,
    image: ImageData,
}

/// The three labels captured by `--capture-states`, in capture order.
///
/// `state-a` and `state-a2` are the same input rendered twice with `state-b`
/// between them, so an A/A2 mismatch is a determinism failure and an A/B
/// mismatch is a real route difference.
const STATE_LABELS: [(&str, bool); 3] =
    [("state-a", false), ("state-b", true), ("state-a2", false)];

/// Device, source and input identity recorded with every result row.
#[derive(Debug, Clone, Serialize)]
struct Identity {
    adapter: String,
    backend: String,
    device_type: String,
    driver: String,
    driver_info: String,
    width: u32,
    height: u32,
    dpi: f64,
    sample_count: u32,
    color_format: String,
    depth_format: String,
    target_size: [u32; 2],
    gpu_timestamps_supported: bool,
    features: String,
    max_storage_buffer_binding_size: u64,
    max_buffer_size: u64,
    /// SHA-256 of the experiment shader source only.
    shader_hash: String,
    /// SHA-256 over every experiment driver source file.
    driver_hash: String,
    /// SHA-256 over the canonical encoding of the scene input.
    scene_hash: String,
}

/// Cached per-frame state for the instanced arms.
#[derive(Default)]
struct FrameState {
    view: Option<LineView>,
    order: Vec<usize>,
    styles: Vec<LineStyle>,
    zorders: Vec<f64>,
    clips: Vec<Option<ClipRect>>,
    data_revisions: Vec<Revision>,
    classes: Vec<Support>,
    flat_points: Vec<[f32; 2]>,
    anchors: Vec<[f64; 2]>,
    point_bases: Vec<u32>,
    /// Absolute ranges into `flat_points`, one list per artist.
    point_runs: Vec<Vec<(u32, u32)>>,
    preparers: Vec<LinePreparer>,
}

/// One artist bound to its committed line and its alternate-frame style.
struct Model {
    line: Line2D,
    artist: Artist,
    base_style: LineStyle,
    alt_style: LineStyle,
}

/// One step of the lifecycle trace.
#[derive(Serialize)]
struct LifecycleRow {
    step: u32,
    label: String,
    artists: usize,
    /// Descriptors resident in the buffer after this step. `None` when the step
    /// does not touch the descriptor buffer.
    resident_descriptors: Option<u32>,
    width: u32,
    height: u32,
    action: &'static str,
    point_bytes: u64,
    descriptor_bytes: u64,
    point_capacity: u64,
    descriptor_capacity: u64,
    buffer_creations: u64,
    growths: u64,
    target_bytes: u64,
    draws: u64,
    non_background_px: Option<u64>,
    image_sha256: Option<String>,
    submitted: bool,
    waited: bool,
    encode_error: Option<String>,
    /// True on the first successful step after a rejected one.
    recovered: bool,
}

/// The whole lifecycle trace plus the convergence verdict.
#[derive(Serialize)]
struct LifecycleTrace {
    rows: Vec<LifecycleRow>,
    first_512_sha256: Option<String>,
    regrown_512_sha256: Option<String>,
    converged: bool,
}

/// One complete result row.
#[derive(Serialize)]
struct RunResult {
    schema: &'static str,
    scene: String,
    mode: &'static str,
    semantic: &'static str,
    arm: &'static str,
    round: u32,
    warmup: usize,
    measured: usize,
    samples_ns: Vec<u64>,
    timings: Vec<FrameTiming>,
    counters: FrameCounters,
    counter_totals: FrameCounters,
    timing_semantics: TimingSemantics,
    counter_sources: &'static [CounterSource],
    identity: Identity,
    peak_rss_bytes: Option<u64>,
    status: String,
    reason: Option<String>,
    #[serde(skip)]
    image: Option<ImageData>,
    image_sha256: Option<String>,
    #[serde(skip)]
    state_images: Vec<StateImage>,
    #[serde(skip)]
    lifecycle: Option<LifecycleTrace>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("the experiment driver requires a release build".into());
    }
    match parse_args()? {
        Invocation::List => {
            println!("scenes:");
            for id in workload::scene_ids() {
                println!("  {id}");
            }
            println!("arms:");
            for arm in [Arm::C0, Arm::C0Instanced, Arm::C0Opaque, Arm::E1, Arm::E2] {
                println!("  {}", arm.label());
            }
            Ok(())
        }
        Invocation::Run(args) => {
            let runs = args.out.join("runs");
            fs::create_dir_all(&runs)
                .map_err(|error| format!("create {}: {error}", runs.display()))?;
            if args.verify || args.capture_states {
                let images = args.out.join("images");
                fs::create_dir_all(&images)
                    .map_err(|error| format!("create {}: {error}", images.display()))?;
            }
            if args.lifecycle {
                let result = run_lifecycle(&args)?;
                write_result(&args.out, &result)?;
                println!(
                    "lifecycle {} r{} status={} steps={}",
                    result.arm,
                    result.round,
                    result.status,
                    result
                        .lifecycle
                        .as_ref()
                        .map(|trace| trace.rows.len())
                        .unwrap_or(0)
                );
                return Ok(());
            }
            let ids: Vec<String> = if args.all {
                workload::scene_ids()
                    .iter()
                    .map(|id| id.to_string())
                    .collect()
            } else {
                vec![args.scene.clone().ok_or("--scene is required")?]
            };
            for id in ids {
                let scene = workload::build(&id)?;
                let result = run_one(&scene, args.arm, &args)?;
                write_result(&args.out, &result)?;
                println!(
                    "{} {} r{} status={} samples={}",
                    result.scene, result.arm, result.round, result.status, result.measured
                );
            }
            Ok(())
        }
    }
}

fn parse_args() -> Result<Invocation, String> {
    let mut args = std::env::args().skip(1);
    let mut scene: Option<String> = None;
    let mut arm: Option<Arm> = None;
    let mut out: Option<PathBuf> = None;
    let mut warmup = 3_usize;
    let mut frames = 20_usize;
    let mut verify = false;
    let mut gpu_timestamps = false;
    let mut capture_states = false;
    let mut lifecycle = false;
    let mut round = 0_u32;
    let mut all = false;
    let mut trace = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--list" => return Ok(Invocation::List),
            "--scene" => scene = Some(args.next().ok_or("--scene needs a value")?),
            "--arm" => {
                let value = args.next().ok_or("--arm needs a value")?;
                arm = Some(Arm::parse(&value)?);
            }
            "--out" => out = Some(PathBuf::from(args.next().ok_or("--out needs a value")?)),
            "--warmup" => {
                warmup = args
                    .next()
                    .ok_or("--warmup needs a value")?
                    .parse()
                    .map_err(|error| format!("--warmup: {error}"))?;
            }
            "--frames" => {
                frames = args
                    .next()
                    .ok_or("--frames needs a value")?
                    .parse()
                    .map_err(|error| format!("--frames: {error}"))?;
            }
            "--verify" => verify = true,
            "--gpu-timestamps" => gpu_timestamps = true,
            "--capture-states" => capture_states = true,
            "--lifecycle" => lifecycle = true,
            "--round" => {
                round = args
                    .next()
                    .ok_or("--round needs a value")?
                    .parse()
                    .map_err(|error| format!("--round: {error}"))?;
            }
            "--all" => all = true,
            "--trace" => trace = true,
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    if all && scene.is_some() {
        return Err("--all and --scene are mutually exclusive".into());
    }
    if lifecycle && (all || scene.is_some()) {
        return Err("--lifecycle takes neither --scene nor --all".into());
    }
    if !all && scene.is_none() && !lifecycle {
        return Err("one of --scene, --all or --lifecycle is required".into());
    }
    Ok(Invocation::Run(RunArgs {
        scene,
        arm: arm.ok_or("--arm is required")?,
        out: out.ok_or("--out is required")?,
        warmup,
        frames,
        verify,
        gpu_timestamps,
        capture_states,
        lifecycle,
        round,
        all,
        trace,
    }))
}

fn run_one(scene: &Scene, arm: Arm, args: &RunArgs) -> Result<RunResult, String> {
    let mut models = build_models(scene)?;
    if arm.is_product() {
        run_product(scene, &mut models, arm, args)
    } else {
        run_experiment(scene, &mut models, arm, args)
    }
}

fn build_models(scene: &Scene) -> Result<Vec<Model>, String> {
    let mut models = Vec::with_capacity(scene.artists.len());
    for (index, artist) in scene.artists.iter().enumerate() {
        let base_style = LineStyle {
            color: artist.color,
            width_points: artist.width_points,
            visible: true,
        };
        let alt_style = LineStyle {
            color: artist.color(true),
            width_points: artist.width(true),
            visible: true,
        };
        let line = Line2D::new(
            LineId::new(index as u64),
            LineData::from_points(artist.base.clone()),
            base_style,
        )
        .map_err(|error| format!("line {index}: {error:?}"))?;
        models.push(Model {
            line,
            artist: artist.clone(),
            base_style,
            alt_style,
        });
    }
    Ok(models)
}

fn fresh_state(count: usize) -> Result<FrameState, String> {
    let mut state = FrameState::default();
    for _ in 0..count {
        state.preparers.push(
            LinePreparer::new(PrepareLimits::default())
                .map_err(|error| format!("preparer: {error:?}"))?,
        );
    }
    Ok(state)
}

/// Commit the selected frame's input, skipping a commit when nothing changed.
fn set_frame(model: &mut Model, alternate: bool) -> Result<(), String> {
    let points = model.artist.points(alternate);
    let style = if alternate {
        model.alt_style
    } else {
        model.base_style
    };
    let data_changed = model.line.data().points() != points;
    let style_changed = model.line.style() != style;
    if !data_changed && !style_changed {
        return Ok(());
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
    Ok(())
}

/// Full painter order: ascending zorder, then insertion index, then slot.
fn painter_order(models: &[Model], alternate: bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..models.len()).collect();
    order.sort_by(|&left, &right| {
        let left_model = &models[left];
        let right_model = &models[right];
        left_model
            .artist
            .zorder(alternate)
            .partial_cmp(&right_model.artist.zorder(alternate))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                left_model
                    .artist
                    .insertion_index
                    .cmp(&right_model.artist.insertion_index)
            })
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
                cap: model.artist.cap,
                join: model.artist.join,
                miter_limit: 4.0,
            },
            dash: model.artist.dash,
        })
        .collect()
}

fn build_slots(models: &[Model], alternate: bool) -> Vec<FrameSlot> {
    models
        .iter()
        .enumerate()
        .map(|(index, model)| FrameSlot {
            slot: index as u32,
            target: FrameTarget::Line(index as u32),
            zorder: model.artist.zorder(alternate),
            insertion_index: model.artist.insertion_index,
            clip: model.artist.clip(alternate),
        })
        .collect()
}

/// Write one frame's upload writes as a JSON record B can replay.
///
/// The record is written after the frame is drawn and before the wait, so it
/// costs nothing in the timed p50/p95 frames. It contains no GPU readback: the
/// payload is the CPU bytes the frame handed to the upload collector.
fn write_upload_trace(
    scene: &Scene,
    arm: Arm,
    alternate: bool,
    entries: &[UploadTraceEntry],
    out: &Path,
) -> Result<(), FrameFailure> {
    #[derive(Serialize)]
    struct Entry<'a> {
        sequence: u64,
        target_id: u64,
        generation: u64,
        offset: u64,
        len: u64,
        capacity: u64,
        source: &'a str,
        payload_sha256: String,
        payload_hex: String,
    }

    #[derive(Serialize)]
    struct Trace<'a> {
        scene: &'a str,
        arm: &'a str,
        alternate: bool,
        writes: usize,
        total_bytes: u64,
        entries: Vec<Entry<'a>>,
    }

    fn source_name(source: UploadSource) -> &'static str {
        match source {
            UploadSource::Uniform => "uniform",
            UploadSource::ArenaPoints => "arena_points",
            UploadSource::ArenaRunIds => "arena_run_ids",
            UploadSource::LinePoints => "line_points",
            UploadSource::LineRunIds => "line_run_ids",
            UploadSource::InstanceDescriptors => "instance_descriptors",
            UploadSource::Compute => "compute",
            UploadSource::Other => "other",
        }
    }

    let entries: Vec<Entry<'_>> = entries
        .iter()
        .map(|entry| Entry {
            sequence: entry.sequence,
            target_id: entry.target_id,
            generation: entry.generation,
            offset: entry.offset,
            len: entry.len,
            capacity: entry.capacity,
            source: source_name(entry.source),
            payload_sha256: sha256_hex(&entry.payload),
            payload_hex: hex(&entry.payload),
        })
        .collect();
    let trace = Trace {
        scene: &scene.id,
        arm: arm.label(),
        alternate,
        writes: entries.len(),
        total_bytes: entries.iter().map(|entry| entry.len).sum(),
        entries,
    };
    let directory = out.join("traces");
    fs::create_dir_all(&directory)
        .map_err(|error| FrameFailure::Failed(format!("trace directory: {error}")))?;
    let path = directory.join(format!("upload-trace-{}-{}.json", scene.id, arm.label()));
    let json = serde_json::to_string_pretty(&trace)
        .map_err(|error| FrameFailure::Failed(format!("trace json: {error}")))?;
    fs::write(&path, json)
        .map_err(|error| FrameFailure::Failed(format!("trace write: {error}")))?;
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn run_product(
    scene: &Scene,
    models: &mut [Model],
    arm: Arm,
    args: &RunArgs,
) -> Result<RunResult, String> {
    let config = RendererConfig {
        width: scene.width,
        height: scene.height,
        background_srgb8: scene.background,
        antialiasing: Antialiasing::Msaa4,
        storage: match arm {
            Arm::C0 | Arm::C0Instanced => StorageStrategy::SharedArena,
            _ => StorageStrategy::PerLine,
        },
        instancing: match arm {
            Arm::C0Instanced => LineInstancing::On,
            _ => LineInstancing::Off,
        },
        ..RendererConfig::default()
    };
    let mut renderer = match arm {
        Arm::C0 | Arm::C0Instanced | Arm::C0Opaque => OffscreenRenderer::new(config),
        _ => return Err("not a product arm".into()),
    }
    .map_err(|error| format!("renderer: {error:?}"))?;
    let info = renderer.info().clone();

    let mut samples_ns = Vec::with_capacity(args.frames);
    let mut timings = Vec::with_capacity(args.frames);
    let mut counters = Vec::with_capacity(args.frames);
    let mut rejection: Option<String> = None;

    for frame in 0..(args.warmup + args.frames) {
        let alternate = frame % 2 == 1;
        match run_product_frame(scene, models, &mut renderer, arm, alternate, None) {
            Ok((timing, frame_counters)) => {
                if frame >= args.warmup {
                    samples_ns.push(timing.total_ns);
                    timings.push(timing);
                    counters.push(frame_counters);
                }
            }
            Err(FrameFailure::Rejected(reason)) => {
                rejection = Some(reason);
                break;
            }
            Err(FrameFailure::Failed(error)) => return Err(error),
        }
    }

    let mut state_images = Vec::new();
    if args.capture_states && rejection.is_none() {
        state_images = capture_states_product(scene, models, &mut renderer, arm)?;
    }

    let image = if args.verify && rejection.is_none() {
        let captured = match state_images.last() {
            Some(state) => state.image.clone(),
            None => match arm {
                Arm::C0 | Arm::C0Instanced => renderer.readback_depth().map(ImageData::from),
                Arm::C0Opaque => renderer.readback().map(ImageData::from),
                _ => unreachable!(),
            }
            .map_err(|error| format!("readback: {error:?}"))?,
        };
        Some(captured)
    } else {
        None
    };

    // Trace payload cloning and JSON serialization must never enter timing
    // samples. Capture the timed final image first, then issue a diagnostic
    // update as the next frame in the same alternating sequence.
    if args.trace && rejection.is_none() {
        let alternate = (args.warmup + args.frames) % 2 == 1;
        run_product_frame(
            scene,
            models,
            &mut renderer,
            arm,
            alternate,
            Some(&args.out),
        )
        .map_err(|error| match error {
            FrameFailure::Rejected(reason) | FrameFailure::Failed(reason) => {
                format!("diagnostic trace frame: {reason}")
            }
        })?;
    }

    let status = if rejection.is_some() {
        "rejected"
    } else {
        "ok"
    };
    let image_sha256 = image.as_ref().map(|image| sha256_hex(&image.rgba));
    Ok(RunResult {
        schema: SCHEMA,
        scene: scene.id.clone(),
        mode: scene.mode.label(),
        semantic: scene.semantic.label(),
        arm: arm.label(),
        round: args.round,
        warmup: args.warmup,
        measured: samples_ns.len(),
        samples_ns,
        counter_totals: sum_counters(&counters),
        counters: counters.last().copied().unwrap_or_default(),
        timings,
        timing_semantics: TimingSemantics::PRODUCT,
        counter_sources: PRODUCT_COUNTER_SOURCES,
        identity: identity_from_product(scene, &info, arm),
        peak_rss_bytes: memory::peak_rss_bytes(),
        status: status.to_string(),
        reason: rejection,
        image,
        image_sha256,
        state_images,
        lifecycle: None,
    })
}

fn run_product_frame(
    scene: &Scene,
    models: &mut [Model],
    renderer: &mut OffscreenRenderer,
    arm: Arm,
    alternate: bool,
    trace_out: Option<&Path>,
) -> Result<(FrameTiming, FrameCounters), FrameFailure> {
    let started = Instant::now();

    let update_started = Instant::now();
    for model in models.iter_mut() {
        set_frame(model, alternate).map_err(FrameFailure::Failed)?;
    }
    let update_ns = nanos(update_started.elapsed());

    let (x, y) = scene.view_ranges(alternate);
    let view = LineView::from_ranges(x, y, scene.viewport(), scene.dpi)
        .map_err(|error| FrameFailure::Failed(format!("view: {error:?}")))?;
    let requests = build_requests(models, view);
    let slots = build_slots(models, alternate);

    if trace_out.is_some() {
        renderer.begin_upload_trace();
    }
    let draw_started = Instant::now();
    let mut depth_report: Option<DepthFrameReport> = None;
    match arm {
        Arm::C0 | Arm::C0Instanced => {
            depth_report = Some(
                renderer
                    .draw_frame_depth(&requests, &[], &slots)
                    .map_err(map_product_error)?,
            );
        }
        Arm::C0Opaque => {
            renderer
                .draw_frame_ordered(&requests, &[], &slots)
                .map_err(map_product_error)?;
        }
        _ => return Err(FrameFailure::Failed("not a product arm".into())),
    }
    let draw_ns = nanos(draw_started.elapsed());
    if let Some(out) = trace_out {
        if let Some(entries) = renderer.take_upload_trace() {
            write_upload_trace(scene, arm, alternate, &entries, out)?;
        }
    }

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

    let mut counters = FrameCounters {
        passes: 1,
        resolves: 1,
        submits: 1,
        ..FrameCounters::default()
    };
    if let Some(report) = depth_report {
        counters.draws = report.line_draws;
        counters.passes = u64::from(report.color_passes);
        counters.resolves = u64::from(report.resolves);
        counters.submits = u64::from(report.submits);
        counters.viewport_sets = report.slots_total;
        counters.frame_upload_bytes = report.upload_bytes;
        counters.supported = report.slots_drawn;
        counters.batches = report.slots_total;
        counters.buffer_creations = u64::from(report.buffer_creations);
        counters.reserved_bytes = report.target_bytes;
        counters.descriptor_upload_bytes = report.instanced_upload_bytes;
        counters.legacy_line_draws = report.legacy_line_draws;
    }
    if let Some(stats) = renderer.last_frame_stats() {
        counters.draws = stats.encoded.draws_emitted;
        counters.scissor_sets = stats.encoded.scissor_sets;
        counters.point_upload_bytes = stats.prepared.point_upload_bytes;
        counters.run_id_upload_bytes = stats.prepared.run_id_upload_bytes;
        counters.uniform_upload_bytes = stats.prepared.uniform_upload_bytes;
        counters.scanned_points = stats.prepared.data_point_scans;
        counters.buffer_creations = u64::from(stats.prepared.buffer_creations);
        counters.batches = stats.encoded.slots_total;
    }

    Ok((
        FrameTiming {
            update_ns,
            prepare_ns: 0,
            pack_ns,
            upload_ns: 0,
            encode_ns,
            submit_ns,
            wait_ns,
            total_ns,
        },
        counters,
    ))
}

fn map_product_error(error: RenderError) -> FrameFailure {
    match error {
        RenderError::DepthUnsupported(reason) => FrameFailure::Rejected(reason.to_string()),
        RenderError::UnsupportedTransparency => {
            FrameFailure::Rejected("unsupported transparency".to_string())
        }
        RenderError::Line(LineError::UnsupportedTransparency) => {
            FrameFailure::Rejected("unsupported transparency".to_string())
        }
        other => FrameFailure::Failed(format!("draw: {other:?}")),
    }
}

fn capture_states_product(
    scene: &Scene,
    models: &mut [Model],
    renderer: &mut OffscreenRenderer,
    arm: Arm,
) -> Result<Vec<StateImage>, String> {
    let mut images = Vec::with_capacity(STATE_LABELS.len());
    for (label, alternate) in STATE_LABELS {
        run_product_frame(scene, models, renderer, arm, alternate, None).map_err(|failure| {
            match failure {
                FrameFailure::Rejected(reason) => format!("capture {label}: rejected: {reason}"),
                FrameFailure::Failed(error) => format!("capture {label}: {error}"),
            }
        })?;
        let image = match arm {
            Arm::C0 | Arm::C0Instanced => renderer.readback_depth(),
            Arm::C0Opaque => renderer.readback(),
            _ => unreachable!(),
        }
        .map_err(|error| format!("capture {label} readback: {error:?}"))?;
        images.push(StateImage {
            label,
            image: ImageData::from(image),
        });
    }
    Ok(images)
}

fn run_experiment(
    scene: &Scene,
    models: &mut [Model],
    arm: Arm,
    args: &RunArgs,
) -> Result<RunResult, String> {
    let mut renderer = ExperimentRenderer::new(scene.width, scene.height)?;
    let mut state = fresh_state(models.len())?;

    let mut samples_ns = Vec::with_capacity(args.frames);
    let mut timings = Vec::with_capacity(args.frames);
    let mut counters = Vec::with_capacity(args.frames);
    let mut rejection: Option<String> = None;

    for frame in 0..(args.warmup + args.frames) {
        let alternate = frame % 2 == 1;
        match run_experiment_frame(
            scene,
            models,
            &mut state,
            &mut renderer,
            arm,
            alternate,
            args.gpu_timestamps,
            FrameAction::Run,
        ) {
            Ok((timing, frame_counters)) => {
                if frame >= args.warmup {
                    samples_ns.push(timing.total_ns);
                    timings.push(timing);
                    counters.push(frame_counters);
                }
            }
            Err(FrameFailure::Rejected(reason)) => {
                rejection = Some(reason);
                break;
            }
            Err(FrameFailure::Failed(error)) => return Err(error),
        }
    }

    let mut state_images = Vec::new();
    if args.capture_states && rejection.is_none() {
        state_images = capture_states_experiment(scene, models, &mut state, &mut renderer, arm)?;
    }

    let image = if args.verify && rejection.is_none() {
        let captured = match state_images.last() {
            Some(state) => state.image.clone(),
            None => ImageData::from(
                renderer
                    .readback()
                    .map_err(|error| format!("readback: {error}"))?,
            ),
        };
        Some(captured)
    } else {
        None
    };
    let image_sha256 = image.as_ref().map(|image| sha256_hex(&image.rgba));
    let status = if rejection.is_some() {
        "rejected"
    } else {
        "ok"
    };
    Ok(RunResult {
        schema: SCHEMA,
        scene: scene.id.clone(),
        mode: scene.mode.label(),
        semantic: scene.semantic.label(),
        arm: arm.label(),
        round: args.round,
        warmup: args.warmup,
        measured: samples_ns.len(),
        samples_ns,
        counter_totals: sum_counters(&counters),
        counters: counters.last().copied().unwrap_or_default(),
        timings,
        timing_semantics: TimingSemantics::EXPERIMENT,
        counter_sources: EXPERIMENT_COUNTER_SOURCES,
        identity: identity_from_experiment(scene, &renderer),
        peak_rss_bytes: memory::peak_rss_bytes(),
        status: status.to_string(),
        reason: rejection,
        image,
        image_sha256,
        state_images,
        lifecycle: None,
    })
}

fn capture_states_experiment(
    scene: &Scene,
    models: &mut [Model],
    state: &mut FrameState,
    renderer: &mut ExperimentRenderer,
    arm: Arm,
) -> Result<Vec<StateImage>, String> {
    let mut images = Vec::with_capacity(STATE_LABELS.len());
    for (label, alternate) in STATE_LABELS {
        run_experiment_frame(
            scene,
            models,
            state,
            renderer,
            arm,
            alternate,
            false,
            FrameAction::Run,
        )
        .map_err(|failure| match failure {
            FrameFailure::Rejected(reason) => format!("capture {label}: rejected: {reason}"),
            FrameFailure::Failed(error) => format!("capture {label}: {error}"),
        })?;
        let image = renderer
            .readback()
            .map_err(|error| format!("capture {label} readback: {error}"))?;
        images.push(StateImage {
            label,
            image: ImageData::from(image),
        });
    }
    Ok(images)
}

/// One frame of the instanced route.
///
/// The prepare pass runs once and caches the compacted points and run ranges.
/// The pack pass then classifies every artist, builds one descriptor per
/// instanced artist and one descriptor per segment per run for a legacy artist,
/// and plans the ordered command stream. A frame rejection returns before any
/// descriptor is built, so a refused frame never reaches the GPU.
fn run_experiment_frame(
    scene: &Scene,
    models: &mut [Model],
    state: &mut FrameState,
    renderer: &mut ExperimentRenderer,
    arm: Arm,
    alternate: bool,
    gpu_timestamps: bool,
    action: FrameAction,
) -> Result<(FrameTiming, FrameCounters), FrameFailure> {
    let started = Instant::now();

    let update_started = Instant::now();
    for model in models.iter_mut() {
        set_frame(model, alternate).map_err(FrameFailure::Failed)?;
    }
    let update_ns = nanos(update_started.elapsed());

    let classes: Vec<Support> = models
        .iter()
        .map(|model| support_of(&model.line, &model.artist))
        .collect();
    if models.len() > RANK_LIMIT {
        return Err(FrameFailure::Rejected(format!(
            "frame-reject: artist-limit: {} > {RANK_LIMIT}",
            models.len()
        )));
    }
    if let Some(class) = classes
        .iter()
        .copied()
        .find(|class| matches!(class, Support::FrameReject(_)))
    {
        let reason = class.reason().unwrap_or("unknown");
        return Err(FrameFailure::Rejected(format!(
            "{}: {reason}",
            class.label()
        )));
    }

    let (x, y) = scene.view_ranges(alternate);
    let view = LineView::from_ranges(x, y, scene.viewport(), scene.dpi)
        .map_err(|error| FrameFailure::Failed(format!("view: {error:?}")))?;

    // Pass 1: prepare every line and learn which ones rescanned their data.
    let prepare_started = Instant::now();
    let mut scanned_points = 0_u64;
    let mut data_changed = false;
    for (model, preparer) in models.iter().zip(state.preparers.iter_mut()) {
        let outcome = preparer
            .prepare(&model.line, &view)
            .map_err(|error| FrameFailure::Failed(format!("prepare: {error:?}")))?;
        scanned_points += outcome.scanned_points as u64;
        data_changed |= outcome.data_changed;
    }
    let prepare_ns = nanos(prepare_started.elapsed());

    // Pass 2: pack descriptors and the ordered command stream.
    let pack_started = Instant::now();
    let alloc_before = alloc_snapshot();

    let order = painter_order(models, alternate);
    let styles: Vec<LineStyle> = models.iter().map(|model| model.line.style()).collect();
    let zorders: Vec<f64> = order
        .iter()
        .map(|&index| models[index].artist.zorder(alternate))
        .collect();
    let clips: Vec<Option<ClipRect>> = order
        .iter()
        .map(|&index| models[index].artist.clip(alternate))
        .collect();
    let data_revisions: Vec<Revision> = models
        .iter()
        .map(|model| model.line.revisions().data)
        .collect();

    let view_changed = state.view != Some(view);
    let order_changed = state.order != order;
    let styles_changed = state.styles != styles;
    let zorders_changed = state.zorders != zorders;
    let clips_changed = state.clips != clips;
    let data_revisions_changed = state.data_revisions != data_revisions;
    let classes_changed = state.classes != classes;

    let points_dirty = data_changed || classes_changed || state.flat_points.is_empty();
    let descriptors_dirty = view_changed
        || order_changed
        || styles_changed
        || zorders_changed
        || clips_changed
        || data_revisions_changed
        || points_dirty;

    if points_dirty {
        state.flat_points.clear();
        state.anchors.clear();
        state.point_bases.clear();
        state.point_runs.clear();
        for (model, preparer) in models.iter().zip(state.preparers.iter_mut()) {
            let outcome = preparer
                .prepare(&model.line, &view)
                .map_err(|error| FrameFailure::Failed(format!("prepare: {error:?}")))?;
            let prepared = outcome.prepared;
            let base = state.flat_points.len() as u32;
            state.anchors.push(prepared.anchor());
            state.point_bases.push(base);
            state.flat_points.extend_from_slice(prepared.points());
            state.point_runs.push(
                prepared
                    .runs()
                    .iter()
                    .map(|run| (base + run.start, base + run.end))
                    .collect(),
            );
        }
    }

    let scale = view.scale();
    let viewport = [scene.width as f32, scene.height as f32];
    let mut descriptors: Vec<InstanceDescriptor> = Vec::with_capacity(models.len());
    let mut slots: Vec<Slot> = Vec::with_capacity(models.len());
    let mut supported_count = 0_u64;
    let mut legacy_count = 0_u64;

    for (rank_index, &model_index) in order.iter().enumerate() {
        let model = &models[model_index];
        let class = classes[model_index];
        let style = model.line.style();
        let clip = model.artist.clip(alternate);
        let anchor_offset = view.anchor_offset(state.anchors[model_index]);
        let width_px = match class {
            Support::Instanced => view
                .width_px(style.width_points)
                .map_err(|error| FrameFailure::Failed(format!("width: {error:?}")))?,
            _ => view.width_px(style.width_points).unwrap_or(0.0),
        };
        let half_width = width_px * 0.5;
        let color = srgb_to_linear_color(style.color);
        let painter_rank = rank_index as u32;
        let start = descriptors.len() as u32;

        match class {
            Support::Instanced => {
                supported_count += 1;
                descriptors.push(descriptor_for(
                    anchor_offset,
                    scale,
                    viewport,
                    half_width,
                    state.point_bases[model_index],
                    color,
                    painter_rank,
                ));
            }
            Support::Legacy(_) => {
                legacy_count += 1;
                for &(run_start, run_end) in &state.point_runs[model_index] {
                    let last = run_end.saturating_sub(1);
                    for point_base in run_start..last {
                        descriptors.push(descriptor_for(
                            anchor_offset,
                            scale,
                            viewport,
                            half_width,
                            point_base,
                            color,
                            painter_rank,
                        ));
                    }
                }
            }
            Support::FrameReject(_) => {
                return Err(FrameFailure::Failed(
                    "frame rejection reached the pack phase".into(),
                ));
            }
        }

        let end = descriptors.len() as u32;
        if end == start {
            continue;
        }
        slots.push(Slot {
            class: match class {
                Support::Instanced => SlotClass::Instanced,
                Support::Legacy(reason) => SlotClass::Legacy(reason),
                Support::FrameReject(_) => unreachable!(),
            },
            start,
            end,
            clip,
            rank: painter_rank,
        });
    }

    let commands = plan_commands(&slots, arm == Arm::E2);
    let pack_alloc = match (alloc_before, alloc_snapshot()) {
        (Some((allocations_before, bytes_before)), Some((allocations_after, bytes_after))) => (
            Some(allocations_after.saturating_sub(allocations_before)),
            Some(bytes_after.saturating_sub(bytes_before)),
        ),
        _ => (None, None),
    };
    let pack_ns = nanos(pack_started.elapsed());

    let (buffers_before, bind_groups_before) = renderer.resource_counts();
    let growths_before = renderer.growths();

    let upload_started = Instant::now();
    let mut point_upload_bytes = 0_u64;
    let mut descriptor_upload_bytes = 0_u64;
    if points_dirty {
        let stats = renderer
            .upload_points(&state.flat_points)
            .map_err(FrameFailure::Failed)?;
        point_upload_bytes = stats.point_bytes;
    }
    if descriptors_dirty {
        let stats = renderer
            .upload_descriptors(&descriptors)
            .map_err(FrameFailure::Failed)?;
        descriptor_upload_bytes = stats.descriptor_bytes;
    }
    let upload_ns = nanos(upload_started.elapsed());

    let (buffers_after, bind_groups_after) = renderer.resource_counts();
    let growths_after = renderer.growths();

    let encode_started = Instant::now();
    let encoder = renderer
        .encode(&commands, scene.background, gpu_timestamps)
        .map_err(FrameFailure::Failed)?;
    let buffer = encoder.finish();
    let encode_ns = nanos(encode_started.elapsed());

    let mut submit_ns = 0_u64;
    let mut wait_ns = 0_u64;
    let mut submits = 0_u64;
    match action {
        FrameAction::Abandon => drop(buffer),
        FrameAction::SubmitNoWait => {
            let submit_started = Instant::now();
            renderer.submit(buffer).map_err(FrameFailure::Failed)?;
            submit_ns = nanos(submit_started.elapsed());
            submits = 1;
        }
        FrameAction::Run => {
            let submit_started = Instant::now();
            renderer.submit(buffer).map_err(FrameFailure::Failed)?;
            submit_ns = nanos(submit_started.elapsed());
            submits = 1;
            let wait_started = Instant::now();
            renderer.wait().map_err(FrameFailure::Failed)?;
            wait_ns = nanos(wait_started.elapsed());
        }
    }

    let total_ns = nanos(started.elapsed());
    let gpu_timestamp_ns = if gpu_timestamps && action == FrameAction::Run {
        renderer.read_timestamps().map_err(FrameFailure::Failed)?
    } else {
        None
    };

    state.view = Some(view);
    state.order = order;
    state.styles = styles;
    state.zorders = zorders;
    state.clips = clips;
    state.data_revisions = data_revisions;
    state.classes = classes;

    let draws = commands
        .iter()
        .filter(|command| scissor_for(command.clip(), scene.width, scene.height).is_some())
        .count() as u64;
    let batch_commands = commands
        .iter()
        .filter(|command| matches!(command, PaintCommand::Batch(_)))
        .count() as u64;
    let legacy_commands = commands
        .iter()
        .filter(|command| matches!(command, PaintCommand::Legacy(_)))
        .count() as u64;
    let counters = FrameCounters {
        draws,
        passes: 1,
        resolves: 1,
        submits,
        bind_group_sets: 1,
        viewport_sets: 1,
        scissor_sets: draws,
        point_upload_bytes,
        descriptor_upload_bytes,
        scanned_points,
        supported: supported_count,
        legacy: legacy_count,
        frame_rejected: 0,
        batches: commands.len() as u64,
        batch_commands,
        legacy_commands,
        buffer_creations: buffers_after.saturating_sub(buffers_before),
        bind_group_creations: bind_groups_after.saturating_sub(bind_groups_before),
        reserved_bytes: renderer.target_bytes(),
        growths: growths_after.saturating_sub(growths_before),
        pack_allocations: pack_alloc.0,
        pack_alloc_bytes: pack_alloc.1,
        gpu_timestamp_ns,
        ..FrameCounters::default()
    };

    Ok((
        FrameTiming {
            update_ns,
            prepare_ns,
            pack_ns,
            upload_ns,
            encode_ns,
            submit_ns,
            wait_ns,
            total_ns,
        },
        counters,
    ))
}

fn descriptor_for(
    anchor_offset: [f64; 2],
    scale: [f64; 2],
    viewport: [f32; 2],
    half_width: f32,
    point_base: u32,
    color: [f32; 4],
    painter_rank: u32,
) -> InstanceDescriptor {
    InstanceDescriptor {
        anchor_offset: [anchor_offset[0] as f32, anchor_offset[1] as f32],
        scale: [scale[0] as f32, scale[1] as f32],
        viewport,
        half_width,
        point_base,
        color,
        painter_rank,
        ..InstanceDescriptor::default()
    }
}

/// Fixed lifecycle replay.
///
/// The sequence stresses the resource lifecycle a product integration has to
/// survive: growth from empty, a hold at the steady state, shrinkage back to
/// empty, regrowth into already-reserved capacity, a peak that forces exactly
/// two growths, a resize round trip, an abandoned encoder, a rejected encode,
/// and two outstanding submissions covered by one wait.
fn run_lifecycle(args: &RunArgs) -> Result<RunResult, String> {
    let mut driver = LifecycleDriver::new()?;
    let width = workload::WIDTH;
    let height = workload::HEIGHT;

    for n in (0..=512).step_by(64) {
        driver.render(n, width, height, "grow", FrameAction::Run)?;
    }
    let mut first_512 = None;
    for _ in 0..4 {
        let hash = driver.render(512, width, height, "hold", FrameAction::Run)?;
        if first_512.is_none() {
            first_512 = hash;
        }
    }
    for n in (0..=448).rev().step_by(64) {
        driver.render(n, width, height, "shrink", FrameAction::Run)?;
    }
    let mut regrown_512 = None;
    for n in (64..=512).step_by(64) {
        let hash = driver.render(n, width, height, "regrow", FrameAction::Run)?;
        if n == 512 {
            regrown_512 = hash;
        }
    }
    for n in (576..=1024).step_by(64) {
        driver.render(n, width, height, "peak", FrameAction::Run)?;
    }
    for _ in 0..2 {
        driver.render(512, width, height, "settle", FrameAction::Run)?;
    }
    driver.resize(320, 240)?;
    driver.render(512, 320, 240, "resize-small", FrameAction::Run)?;
    driver.resize(640, 480)?;
    driver.render(512, 640, 480, "resize-restore", FrameAction::Run)?;
    driver.render(512, 640, 480, "abandon-encoder", FrameAction::Abandon)?;
    driver.reject_encode(640, 480)?;
    driver.render(448, 640, 480, "double-submit-a", FrameAction::SubmitNoWait)?;
    driver.render(512, 640, 480, "double-submit-b", FrameAction::SubmitNoWait)?;
    driver.wait_row("double-submit-wait")?;
    let final_hash = driver.render(512, 640, 480, "final", FrameAction::Run)?;

    let converged = first_512.is_some() && first_512 == regrown_512;
    let trace = LifecycleTrace {
        rows: driver.rows,
        first_512_sha256: first_512,
        regrown_512_sha256: regrown_512,
        converged,
    };
    let image = driver
        .renderer
        .readback()
        .map(ImageData::from)
        .map_err(|error| format!("lifecycle readback: {error}"))?;
    let mut identity = identity_from_experiment_size(&driver.renderer, 640, 480);
    identity.scene_hash = lifecycle_scene_hash(&trace.rows);
    Ok(RunResult {
        schema: SCHEMA,
        scene: "lifecycle".to_string(),
        mode: "lifecycle",
        semantic: "n/a",
        arm: Arm::E2.label(),
        round: args.round,
        warmup: 0,
        measured: trace.rows.len(),
        samples_ns: Vec::new(),
        timings: Vec::new(),
        counters: FrameCounters::default(),
        counter_totals: FrameCounters::default(),
        timing_semantics: TimingSemantics::EXPERIMENT,
        counter_sources: EXPERIMENT_COUNTER_SOURCES,
        identity,
        peak_rss_bytes: memory::peak_rss_bytes(),
        status: if converged { "ok" } else { "diverged" }.to_string(),
        reason: None,
        image_sha256: final_hash,
        image: Some(image),
        state_images: Vec::new(),
        lifecycle: Some(trace),
    })
}

/// Canonical hash of the lifecycle script: every step's label, artist count and
/// target size. Two runs of the same script produce the same hash even though
/// the driver rebuilds its `Line2D` objects from scratch each step.
fn lifecycle_scene_hash(rows: &[LifecycleRow]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"lifecycle");
    hasher.update(&(rows.len() as u64).to_le_bytes());
    for row in rows {
        hasher.update(row.label.as_bytes());
        hasher.update(&(row.label.len() as u64).to_le_bytes());
        hasher.update(&(row.artists as u64).to_le_bytes());
        hasher.update(&row.width.to_le_bytes());
        hasher.update(&row.height.to_le_bytes());
        hasher.update(row.action.as_bytes());
        hasher.update(&(row.action.len() as u64).to_le_bytes());
    }
    hasher.finish_hex()
}

struct LifecycleDriver {
    renderer: ExperimentRenderer,
    rows: Vec<LifecycleRow>,
    step: u32,
    background: [u8; 4],
    /// Set when a step rejects; the next successful step reports `recovered`.
    pending_recovery: bool,
}

impl LifecycleDriver {
    fn new() -> Result<Self, String> {
        Ok(Self {
            renderer: ExperimentRenderer::new(workload::WIDTH, workload::HEIGHT)?,
            rows: Vec::new(),
            step: 0,
            background: workload::BACKGROUND,
            pending_recovery: false,
        })
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        self.renderer.resize(width, height)
    }

    fn render(
        &mut self,
        artists: usize,
        width: u32,
        height: u32,
        label: &str,
        action: FrameAction,
    ) -> Result<Option<String>, String> {
        let scene = lifecycle_scene(artists, width, height);
        let mut models = build_models(&scene)?;
        let mut state = fresh_state(models.len())?;
        let outcome = run_experiment_frame(
            &scene,
            &mut models,
            &mut state,
            &mut self.renderer,
            Arm::E2,
            false,
            false,
            action,
        );

        let mut row = LifecycleRow {
            step: self.step,
            label: label.to_string(),
            artists,
            resident_descriptors: None,
            width,
            height,
            action: action_label(action),
            point_bytes: 0,
            descriptor_bytes: 0,
            point_capacity: self.renderer.points_capacity(),
            descriptor_capacity: self.renderer.descriptors_capacity(),
            buffer_creations: 0,
            growths: 0,
            target_bytes: self.renderer.target_bytes(),
            draws: 0,
            non_background_px: None,
            image_sha256: None,
            submitted: action != FrameAction::Abandon,
            waited: action == FrameAction::Run,
            encode_error: None,
            recovered: false,
        };
        self.step += 1;

        let mut hash = None;
        match outcome {
            Ok((_, counters)) => {
                row.point_bytes = counters.point_upload_bytes;
                row.descriptor_bytes = counters.descriptor_upload_bytes;
                row.buffer_creations = counters.buffer_creations;
                row.growths = counters.growths;
                row.draws = counters.draws;
                row.resident_descriptors = Some(self.renderer.descriptors_len());
                if action == FrameAction::Run {
                    let image = self
                        .renderer
                        .readback()
                        .map(ImageData::from)
                        .map_err(|error| format!("{label} readback: {error}"))?;
                    row.non_background_px = Some(non_background_px(&image, self.background));
                    let digest = sha256_hex(&image.rgba);
                    row.image_sha256 = Some(digest.clone());
                    hash = Some(digest);
                }
            }
            Err(FrameFailure::Rejected(reason)) => {
                row.encode_error = Some(reason);
            }
            Err(FrameFailure::Failed(error)) => return Err(format!("{label}: {error}")),
        }
        row.recovered = self.pending_recovery && row.encode_error.is_none();
        self.pending_recovery = row.encode_error.is_some();
        self.rows.push(row);
        Ok(hash)
    }

    fn wait_row(&mut self, label: &str) -> Result<(), String> {
        self.renderer.wait()?;
        let row = LifecycleRow {
            step: self.step,
            label: label.to_string(),
            artists: 0,
            resident_descriptors: Some(self.renderer.descriptors_len()),
            width: self.renderer.size().0,
            height: self.renderer.size().1,
            action: "wait",
            point_bytes: 0,
            descriptor_bytes: 0,
            point_capacity: self.renderer.points_capacity(),
            descriptor_capacity: self.renderer.descriptors_capacity(),
            buffer_creations: 0,
            growths: 0,
            target_bytes: self.renderer.target_bytes(),
            draws: 0,
            non_background_px: None,
            image_sha256: None,
            submitted: false,
            waited: true,
            encode_error: None,
            recovered: false,
        };
        self.step += 1;
        self.rows.push(row);
        Ok(())
    }

    fn reject_encode(&mut self, width: u32, height: u32) -> Result<(), String> {
        let resident = self.renderer.descriptors_len();
        let bogus = vec![PaintCommand::Batch(Batch {
            start: 0,
            end: resident.saturating_add(1),
            clip: None,
        })];
        let error = self.renderer.encode(&bogus, self.background, false).err();
        let row = LifecycleRow {
            step: self.step,
            label: "reject-encode".to_string(),
            artists: 0,
            resident_descriptors: Some(resident),
            width,
            height,
            action: "reject-encode",
            point_bytes: 0,
            descriptor_bytes: 0,
            point_capacity: self.renderer.points_capacity(),
            descriptor_capacity: self.renderer.descriptors_capacity(),
            buffer_creations: 0,
            growths: 0,
            target_bytes: self.renderer.target_bytes(),
            draws: 0,
            non_background_px: None,
            image_sha256: None,
            submitted: false,
            waited: false,
            encode_error: error,
            recovered: false,
        };
        self.pending_recovery = row.encode_error.is_some();
        self.step += 1;
        self.rows.push(row);
        Ok(())
    }
}

fn action_label(action: FrameAction) -> &'static str {
    match action {
        FrameAction::Run => "run",
        FrameAction::Abandon => "abandon",
        FrameAction::SubmitNoWait => "submit-no-wait",
    }
}

fn lifecycle_scene(artists: usize, width: u32, height: u32) -> Scene {
    Scene {
        id: format!("lifecycle-{artists}"),
        artists: (0..artists)
            .map(|index| workload::short_artist(index, 0.5))
            .collect(),
        mode: Mode::Static,
        semantic: Semantic::Transparent,
        width,
        height,
        dpi: workload::DPI,
        background: workload::BACKGROUND,
        alt_view: None,
    }
}

fn non_background_px(image: &ImageData, background: [u8; 4]) -> u64 {
    let mut count = 0_u64;
    for pixel in image.rgba.chunks_exact(4) {
        if pixel != &background[..] {
            count += 1;
        }
    }
    count
}

fn identity_from_product(scene: &Scene, info: &RendererInfo, arm: Arm) -> Identity {
    Identity {
        adapter: info.adapter.clone(),
        backend: info.backend.clone(),
        device_type: info.device_type.clone(),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        width: scene.width,
        height: scene.height,
        dpi: scene.dpi,
        sample_count: info.sample_count,
        color_format: info.format.clone(),
        depth_format: "n/a".to_string(),
        target_size: [scene.width, scene.height],
        gpu_timestamps_supported: false,
        features: "n/a".to_string(),
        max_storage_buffer_binding_size: 0,
        max_buffer_size: 0,
        shader_hash: shader_hash(arm),
        driver_hash: driver_hash(),
        scene_hash: scene_hash(scene),
    }
}

fn identity_from_experiment(scene: &Scene, renderer: &ExperimentRenderer) -> Identity {
    let mut identity = identity_from_experiment_size(renderer, scene.width, scene.height);
    identity.scene_hash = scene_hash(scene);
    identity
}

fn identity_from_experiment_size(
    renderer: &ExperimentRenderer,
    width: u32,
    height: u32,
) -> Identity {
    let info = renderer.adapter_info();
    Identity {
        adapter: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        width,
        height,
        dpi: workload::DPI,
        sample_count: SAMPLE_COUNT,
        color_format: format!("{COLOR_FORMAT:?}"),
        depth_format: format!("{DEPTH_FORMAT:?}"),
        target_size: {
            let (width, height) = renderer.size();
            [width, height]
        },
        gpu_timestamps_supported: renderer.supports_timestamps(),
        features: format!("{:?}", renderer.features()),
        max_storage_buffer_binding_size: renderer.limits().max_storage_buffer_binding_size,
        max_buffer_size: renderer.limits().max_buffer_size,
        shader_hash: shader_hash(Arm::E1),
        driver_hash: driver_hash(),
        scene_hash: String::new(),
    }
}

/// Hash of the shader that actually produced the image.
///
/// The product arms run the product's shader, so hashing the experiment's copy
/// would misreport the identity of a product frame.
fn shader_hash(arm: Arm) -> String {
    if arm.is_product() {
        sha256_hex(include_bytes!(
            "../../../src-core/gx-engine/src/render/line/instanced.wgsl"
        ))
    } else {
        sha256_hex(include_bytes!("instanced.wgsl"))
    }
}

/// SHA-256 over every driver source file, each prefixed by its name and length.
fn driver_hash() -> String {
    let mut hasher = Sha256::new();
    for (name, bytes) in [
        ("main.rs", &include_bytes!("main.rs")[..]),
        ("batch.rs", &include_bytes!("batch.rs")[..]),
        ("descriptors.rs", &include_bytes!("descriptors.rs")[..]),
        ("metrics.rs", &include_bytes!("metrics.rs")[..]),
        ("pipeline.rs", &include_bytes!("pipeline.rs")[..]),
        ("png.rs", &include_bytes!("png.rs")[..]),
        ("renderer.rs", &include_bytes!("renderer.rs")[..]),
        ("workload.rs", &include_bytes!("workload.rs")[..]),
    ] {
        hasher.update(name.as_bytes());
        hasher.update(&[0]);
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    hasher.finish_hex()
}

/// Canonical byte encoding of the scene input.
///
/// Every field that can change a rendered pixel is written in a fixed order, so
/// two runs that hash equal consumed the same input.
fn scene_hash(scene: &Scene) -> String {
    let mut bytes: Vec<u8> = Vec::new();
    bytes.extend_from_slice(scene.id.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(scene.mode.label().as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(scene.semantic.label().as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&scene.width.to_le_bytes());
    bytes.extend_from_slice(&scene.height.to_le_bytes());
    bytes.extend_from_slice(&scene.dpi.to_le_bytes());
    bytes.extend_from_slice(&scene.background);
    match scene.alt_view {
        None => bytes.push(0),
        Some((x, y)) => {
            bytes.push(1);
            for value in [x[0], x[1], y[0], y[1]] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
    bytes.extend_from_slice(&(scene.artists.len() as u64).to_le_bytes());
    for artist in &scene.artists {
        bytes.extend_from_slice(&artist.zorder.to_le_bytes());
        put_option_f64(&mut bytes, artist.alt_zorder);
        bytes.extend_from_slice(&artist.insertion_index.to_le_bytes());
        put_points(&mut bytes, &artist.base);
        put_points(&mut bytes, &artist.alt);
        put_color(&mut bytes, artist.color);
        put_option_color(&mut bytes, artist.alt_color);
        bytes.extend_from_slice(&artist.width_points.to_le_bytes());
        put_option_f64(&mut bytes, artist.alt_width_points);
        bytes.push(cap_code(artist.cap));
        bytes.push(join_code(artist.join));
        match artist.dash {
            None => bytes.push(0),
            Some(dash) => {
                bytes.push(1);
                let intervals = dash.intervals_points();
                bytes.extend_from_slice(&(intervals.len() as u32).to_le_bytes());
                for value in intervals {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                bytes.extend_from_slice(&dash.offset_points().to_le_bytes());
                bytes.push(cap_code(dash.cap()));
                bytes.push(join_code(dash.join()));
                bytes.extend_from_slice(&dash.miter_limit().to_le_bytes());
            }
        }
        put_clip(&mut bytes, artist.clip);
        match artist.alt_clip {
            None => bytes.push(0),
            Some(clip) => {
                bytes.push(1);
                put_clip(&mut bytes, clip);
            }
        }
    }
    sha256_hex(&bytes)
}

fn put_option_f64(bytes: &mut Vec<u8>, value: Option<f64>) {
    match value {
        None => bytes.push(0),
        Some(value) => {
            bytes.push(1);
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
}

fn put_option_color(bytes: &mut Vec<u8>, value: Option<[f32; 4]>) {
    match value {
        None => bytes.push(0),
        Some(value) => {
            bytes.push(1);
            put_color(bytes, value);
        }
    }
}

fn put_color(bytes: &mut Vec<u8>, color: [f32; 4]) {
    for value in color {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

fn put_points(bytes: &mut Vec<u8>, points: &[[f64; 2]]) {
    bytes.extend_from_slice(&(points.len() as u64).to_le_bytes());
    for point in points {
        bytes.extend_from_slice(&point[0].to_le_bytes());
        bytes.extend_from_slice(&point[1].to_le_bytes());
    }
}

fn put_clip(bytes: &mut Vec<u8>, clip: Option<ClipRect>) {
    match clip {
        None => bytes.push(0),
        Some(rect) => {
            bytes.push(1);
            for value in [rect.min_x(), rect.min_y(), rect.max_x(), rect.max_y()] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
    }
}

fn cap_code(cap: LineCap) -> u8 {
    match cap {
        LineCap::Butt => 0,
        LineCap::Square => 1,
        LineCap::Round => 2,
    }
}

fn join_code(join: LineJoin) -> u8 {
    match join {
        LineJoin::Miter => 0,
        LineJoin::Bevel => 1,
        LineJoin::Round => 2,
    }
}

fn sum_counters(counters: &[FrameCounters]) -> FrameCounters {
    let mut total = FrameCounters::default();
    for counter in counters {
        total.draws += counter.draws;
        total.passes += counter.passes;
        total.resolves += counter.resolves;
        total.submits += counter.submits;
        total.bind_group_sets += counter.bind_group_sets;
        total.viewport_sets += counter.viewport_sets;
        total.scissor_sets += counter.scissor_sets;
        total.point_upload_bytes += counter.point_upload_bytes;
        total.run_id_upload_bytes += counter.run_id_upload_bytes;
        total.uniform_upload_bytes += counter.uniform_upload_bytes;
        total.descriptor_upload_bytes += counter.descriptor_upload_bytes;
        total.frame_upload_bytes += counter.frame_upload_bytes;
        total.scanned_points += counter.scanned_points;
        total.supported += counter.supported;
        total.legacy += counter.legacy;
        total.frame_rejected += counter.frame_rejected;
        total.batches += counter.batches;
        total.batch_commands += counter.batch_commands;
        total.legacy_commands += counter.legacy_commands;
        total.buffer_creations += counter.buffer_creations;
        total.bind_group_creations += counter.bind_group_creations;
        total.reserved_bytes += counter.reserved_bytes;
        total.growths += counter.growths;
        total.pack_allocations = sum_option(total.pack_allocations, counter.pack_allocations);
        total.pack_alloc_bytes = sum_option(total.pack_alloc_bytes, counter.pack_alloc_bytes);
        total.gpu_timestamp_ns = sum_option(total.gpu_timestamp_ns, counter.gpu_timestamp_ns);
    }
    total
}

fn sum_option(total: Option<u64>, value: Option<u64>) -> Option<u64> {
    match (total, value) {
        (None, None) => None,
        (left, right) => Some(left.unwrap_or(0) + right.unwrap_or(0)),
    }
}

fn write_result(out: &Path, result: &RunResult) -> Result<(), String> {
    let json = serde_json::to_string_pretty(result).map_err(|error| format!("json: {error}"))?;
    let stem = format!("{}.{}.r{}", result.scene, result.arm, result.round);
    let path = out.join("runs").join(format!("{stem}.json"));
    fs::write(&path, json).map_err(|error| format!("write {}: {error}", path.display()))?;
    if let Some(trace) = result.lifecycle.as_ref() {
        let trace_json =
            serde_json::to_string_pretty(trace).map_err(|error| format!("json: {error}"))?;
        let trace_path = out.join("runs").join(format!("{stem}.lifecycle.json"));
        fs::write(&trace_path, trace_json)
            .map_err(|error| format!("write {}: {error}", trace_path.display()))?;
    }
    if result.image.is_some() || !result.state_images.is_empty() {
        let images = out.join("images");
        fs::create_dir_all(&images)
            .map_err(|error| format!("create {}: {error}", images.display()))?;
        if let Some(image) = result.image.as_ref() {
            write_image(&images, &stem, image)?;
        }
        for state in &result.state_images {
            write_image(&images, &format!("{stem}.{}", state.label), &state.image)?;
        }
    }
    Ok(())
}

fn write_image(images: &Path, stem: &str, image: &ImageData) -> Result<(), String> {
    let rgba_path = images.join(format!("{stem}.rgba"));
    fs::write(&rgba_path, &image.rgba)
        .map_err(|error| format!("write {}: {error}", rgba_path.display()))?;
    let png_path = images.join(format!("{stem}.png"));
    png::write_png(&png_path, image.width, image.height, &image.rgba)
        .map_err(|error| format!("write {}: {error}", png_path.display()))?;
    Ok(())
}

fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_to_linear_color([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a]
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(feature = "alloc-count")]
mod alloc_count {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU64, Ordering};

    static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);

    pub struct Counting;

    // SAFETY: every method forwards to `System` with the same arguments it was
    // given, and the counters are plain atomics with no allocation.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    pub fn snapshot() -> (u64, u64) {
        (
            ALLOCATIONS.load(Ordering::Relaxed),
            BYTES.load(Ordering::Relaxed),
        )
    }
}

#[cfg(feature = "alloc-count")]
#[global_allocator]
static GLOBAL_ALLOCATOR: alloc_count::Counting = alloc_count::Counting;

#[cfg(feature = "alloc-count")]
fn alloc_snapshot() -> Option<(u64, u64)> {
    Some(alloc_count::snapshot())
}

#[cfg(not(feature = "alloc-count"))]
fn alloc_snapshot() -> Option<(u64, u64)> {
    None
}

#[allow(unsafe_code)]
mod memory {
    use core::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub(super) fn peak_rss_bytes() -> Option<u64> {
        let mut counters = ProcessMemoryCounters::default();
        counters.cb = core::mem::size_of::<ProcessMemoryCounters>() as u32;
        // SAFETY: both calls take the current process pseudo-handle and a
        // correctly sized, writable structure; the handle is never closed.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
        (ok != 0).then_some(counters.peak_working_set_size as u64)
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finish_hex()
}

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    length: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buffer: [0; 64],
            buffered: 0,
            length: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let take = (64 - self.buffered).min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
    }

    fn finish_hex(mut self) -> String {
        let bit_length = self.length.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buffered != 56 {
            self.update(&[0]);
        }
        self.update(&bit_length.to_be_bytes());
        self.state
            .iter()
            .map(|word| format!("{word:08x}"))
            .collect()
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a_2f98,
            0x7137_4491,
            0xb5c0_fbcf,
            0xe9b5_dba5,
            0x3956_c25b,
            0x59f1_11f1,
            0x923f_82a4,
            0xab1c_5ed5,
            0xd807_aa98,
            0x1283_5b01,
            0x2431_85be,
            0x550c_7dc3,
            0x72be_5d74,
            0x80de_b1fe,
            0x9bdc_06a7,
            0xc19b_f174,
            0xe49b_69c1,
            0xefbe_4786,
            0x0fc1_9dc6,
            0x240c_a1cc,
            0x2de9_2c6f,
            0x4a74_84aa,
            0x5cb0_a9dc,
            0x76f9_88da,
            0x983e_5152,
            0xa831_c66d,
            0xb003_27c8,
            0xbf59_7fc7,
            0xc6e0_0bf3,
            0xd5a7_9147,
            0x06ca_6351,
            0x1429_2967,
            0x27b7_0a85,
            0x2e1b_2138,
            0x4d2c_6dfc,
            0x5338_0d13,
            0x650a_7354,
            0x766a_0abb,
            0x81c2_c92e,
            0x9272_2c85,
            0xa2bf_e8a1,
            0xa81a_664b,
            0xc24b_8b70,
            0xc76c_51a3,
            0xd192_e819,
            0xd699_0624,
            0xf40e_3585,
            0x106a_a070,
            0x19a4_c116,
            0x1e37_6c08,
            0x2748_774c,
            0x34b0_bcb5,
            0x391c_0cb3,
            0x4ed8_aa4a,
            0x5b9c_ca4f,
            0x682e_6ff3,
            0x748f_82ee,
            0x78a5_636f,
            0x84c8_7814,
            0x8cc7_0208,
            0x90be_fffa,
            0xa450_6ceb,
            0xbef9_a3f7,
            0xc671_78f2,
        ];
        let mut w = [0_u32; 64];
        for (index, chunk) in block.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
}
