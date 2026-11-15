//! Cached dense prepare experiment driver.
//!
//! Three arms run one frozen input through the product depth route:
//!
//! - `c0` control: frozen U3, merged points and the legacy write skip;
//! - `e0` the same product path with the observation-only prepare split;
//! - `e1` the slot and generation index, which refuses to run until it exists.
//!
//! The endpoint is `total_ns`: from the first model commit of a frame to the
//! end of the wait for that frame's submission. `prepare_ns` is the product
//! prepare call, and `split` divides that same call into the stages prepare
//! already runs.
//!
//! This driver is a measurement instrument. It is never run as part of static
//! development: every performance and image claim stays NOT_RUN until an
//! authorized run produces the files under `output/`.

mod alloc;
mod arms;
mod capture;
mod metrics;
mod png;
mod runner;
mod sha256;
mod workload;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;

use arms::Arm;
use capture::{StateImage, base_state_is_deterministic, write_image};
use metrics::{FrameCounters, FrameTiming, Percentiles, PrepareSplit, TimingSemantics};
use workload::Scene;

#[global_allocator]
static ALLOCATOR: alloc::CountingAllocator = alloc::CountingAllocator;

const SCHEMA: &str = "gx.cached-dense-prepare.result/1";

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
    round: u32,
    all: bool,
    verify: bool,
    capture_states: bool,
}

/// Device and input identity recorded with every result row.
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
    scene_hash: String,
}

/// One arm's result for one scene.
#[derive(Serialize)]
struct RunResult {
    schema: &'static str,
    scene: String,
    arm: &'static str,
    arm_description: &'static str,
    merge_points: bool,
    skip_legacy_uniforms: bool,
    round: u32,
    warmup: usize,
    measured: usize,
    samples_ns: Vec<u64>,
    percentiles: Percentiles,
    prepare_percentiles: Percentiles,
    split_percentiles: SplitPercentiles,
    timings: Vec<FrameTiming>,
    splits: Vec<PrepareSplit>,
    counter_totals: FrameCounters,
    counters: FrameCounters,
    timing_semantics: TimingSemantics,
    identity: Identity,
    status: String,
    reason: Option<String>,
    image_sha256: Option<String>,
    state_sha256: Vec<(&'static str, String)>,
    state_deterministic: Option<bool>,
}

/// p50 and p95 of every prepare stage.
#[derive(Debug, Clone, Copy, Default, Serialize)]
struct SplitPercentiles {
    validate: Percentiles,
    reserve: Percentiles,
    geometry: Percentiles,
    geometry_scan: Percentiles,
    geometry_bookkeeping: Percentiles,

    instances: Percentiles,
    legacy: Percentiles,
    upload: Percentiles,
    finish: Percentiles,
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
            for scene in Scene::matrix() {
                println!("  {}", scene.id);
            }
            println!("arms:");
            for arm in Arm::all() {
                println!(
                    "  {}  {}{}",
                    arm.label(),
                    arm.description(),
                    if arm.is_implemented() {
                        ""
                    } else {
                        "  (NOT_IMPLEMENTED)"
                    }
                );
            }
            Ok(())
        }
        Invocation::Run(args) => {
            let runs = args.out.join("runs");
            fs::create_dir_all(&runs).map_err(|error| format!("create {runs:?}: {error}"))?;
            if args.verify || args.capture_states {
                let images = args.out.join("images");
                fs::create_dir_all(&images)
                    .map_err(|error| format!("create {images:?}: {error}"))?;
            }
            let scenes: Vec<Scene> = if args.all {
                Scene::matrix()
            } else {
                vec![Scene::by_id(
                    args.scene
                        .as_deref()
                        .ok_or("--scene or --all is required")?,
                )?]
            };
            for scene in &scenes {
                let result = run_one(scene, &args)?;
                write_result(&args.out, &result)?;
                println!(
                    "{} {} r{} status={} total_p50={}ns total_p95={}ns prepare_p50={}ns copies={} merged_spans={} data_changed={} style_changed={}",
                    result.scene,
                    result.arm,
                    result.round,
                    result.status,
                    result.percentiles.p50,
                    result.percentiles.p95,
                    result.prepare_percentiles.p50,
                    result.counters.copies,
                    result.counters.merged_point_spans,
                    result.counters.data_changed,
                    result.counters.style_changed,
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
    let mut warmup = 60_usize;
    let mut frames = 200_usize;
    let mut round = 0_u32;
    let mut all = false;
    let mut verify = false;
    let mut capture_states = false;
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
            "--round" => {
                round = args
                    .next()
                    .ok_or("--round needs a value")?
                    .parse()
                    .map_err(|error| format!("--round: {error}"))?;
            }
            "--all" => all = true,
            "--verify" => verify = true,
            "--capture-states" => capture_states = true,
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    if all && scene.is_some() {
        return Err("--all and --scene are mutually exclusive".into());
    }
    if !all && scene.is_none() {
        return Err("one of --scene or --all is required".into());
    }
    Ok(Invocation::Run(RunArgs {
        scene,
        arm: arm.ok_or("--arm is required")?,
        out: out.ok_or("--out is required")?,
        warmup,
        frames,
        round,
        all,
        verify,
        capture_states,
    }))
}

fn run_one(scene: &Scene, args: &RunArgs) -> Result<RunResult, String> {
    let mut run = runner::run_arm(scene, args.arm, args.warmup, args.frames)?;
    let mut samples = run
        .timings
        .iter()
        .map(|timing| timing.total_ns)
        .collect::<Vec<_>>();
    let percentiles = Percentiles::of(&mut samples);
    let mut prepares = run
        .timings
        .iter()
        .map(|timing| timing.prepare_ns)
        .collect::<Vec<_>>();
    let prepare_percentiles = Percentiles::of(&mut prepares);
    let split_percentiles = split_percentiles(&run.splits);
    let counter_totals = run
        .counters
        .iter()
        .copied()
        .fold(FrameCounters::default(), FrameCounters::add);
    let counters = run.counters.last().copied().unwrap_or_default();

    let mut image_sha256 = None;
    let mut state_sha256 = Vec::new();
    let mut state_deterministic = None;
    if args.capture_states || args.verify {
        let mut models = std::mem::take(&mut run.models);
        let images = capture::capture_states(scene, &mut run.renderer, |renderer, alternate| {
            runner::draw_state(scene, &mut models, renderer, alternate)
        })?;
        state_deterministic = base_state_is_deterministic(&images);
        state_sha256 = images
            .iter()
            .map(|image| (image.label, image.sha256.clone()))
            .collect();
        if let Some(base) = images.iter().find(|image| image.label == "state-a") {
            image_sha256 = Some(base.sha256.clone());
        }
        let stem = format!("{}.{}.r{}", scene.id, args.arm.label(), args.round);
        if args.capture_states {
            write_states(&args.out, &stem, &images)?;
        }
        if args.verify {
            let dir = args.out.join("images");
            fs::create_dir_all(&dir).map_err(|error| format!("create {dir:?}: {error}"))?;
            for image in &images {
                write_image(&dir, &format!("{stem}.{}", image.label), image)?;
            }
        }
    }

    Ok(RunResult {
        schema: SCHEMA,
        scene: scene.id.clone(),
        arm: args.arm.label(),
        arm_description: args.arm.description(),
        merge_points: args.arm.merge_points(),
        skip_legacy_uniforms: args.arm.skip_legacy(),
        round: args.round,
        warmup: args.warmup,
        measured: samples.len(),
        samples_ns: samples,
        percentiles,
        prepare_percentiles,
        split_percentiles,
        timings: run.timings,
        splits: run.splits,
        counter_totals,
        counters,
        timing_semantics: TimingSemantics::PRODUCT,
        identity: Identity {
            adapter: run.info.adapter.clone(),
            backend: run.info.backend.clone(),
            device_type: run.info.device_type.clone(),
            driver: run.info.driver.clone(),
            driver_info: run.info.driver_info.clone(),
            width: workload::WIDTH,
            height: workload::HEIGHT,
            dpi: workload::DPI,
            sample_count: run.info.sample_count,
            color_format: run.info.format.clone(),
            scene_hash: sha256::sha256_hex(&workload::scene_bytes(scene)),
        },
        status: "ok".to_string(),
        reason: None,
        image_sha256,
        state_sha256,
        state_deterministic,
    })
}

fn split_percentiles(splits: &[PrepareSplit]) -> SplitPercentiles {
    let pick = |field: fn(&PrepareSplit) -> u64| {
        let mut values: Vec<u64> = splits.iter().map(field).collect();
        Percentiles::of(&mut values)
    };
    SplitPercentiles {
        validate: pick(|split| split.validate_ns),
        reserve: pick(|split| split.reserve_ns),
        geometry: pick(|split| split.geometry_ns),
        geometry_scan: pick(|split| split.geometry_scan_ns),
        geometry_bookkeeping: pick(|split| split.geometry_bookkeeping_ns),

        instances: pick(|split| split.instances_ns),
        legacy: pick(|split| split.legacy_ns),
        upload: pick(|split| split.upload_ns),
        finish: pick(|split| split.finish_ns),
    }
}

fn write_result(out: &Path, result: &RunResult) -> Result<(), String> {
    let json = serde_json::to_string_pretty(result).map_err(|error| format!("json: {error}"))?;
    let stem = format!("{}.{}.r{}", result.scene, result.arm, result.round);
    let path = out.join("runs").join(format!("{stem}.json"));
    fs::write(&path, json).map_err(|error| format!("write {path:?}: {error}"))?;
    Ok(())
}

/// Write captured states next to the run record.
fn write_states(out: &Path, stem: &str, images: &[StateImage]) -> Result<(), String> {
    let dir = out.join("images");
    fs::create_dir_all(&dir).map_err(|error| format!("create {dir:?}: {error}"))?;
    for image in images {
        write_image(&dir, &format!("{stem}.{}", image.label), image)?;
    }
    Ok(())
}
