//! Fill spike driver.
//!
//! ```text
//! cargo run --release -- <run-dir> [--ref <agg-script>] [--skip-bench]
//! ```
//!
//! # What one run produces
//!
//! | file | content |
//! |---|---|
//! | `run.json` | adapter, backend, feature set, sizes, UTC start, source hashes |
//! | `correctness.json` | every scene's CPU result, GPU comparison and negative control |
//! | `images.json` | the audit summary: frames, semantic failures, detected controls |
//! | `bench.json` | the audit summary: rounds, samples, per-workload p50/p95 |
//! | `bench-samples.csv` | every raw sample with round, arm, workload and endpoint |
//! | `bench/*.json` | per-workload detail, plus `f2.json` and `scale.json` |
//! | `images/<scene>-{reference,candidate,diff}.png` | the comparison triple |
//!
//! # Module layout
//!
//! | module | responsibility |
//! |---|---|
//! | [`correctness`] | scenes, Agg reference, comparison, negative control |
//! | [`bench`] | paired arms, F2 route A/B, scale matrix, Agg timing |
//! | [`evidence`] | source hashing, JSON and PNG output, run directory |
//!
//! # Endpoints
//!
//! Four endpoints are reported separately and never merged:
//!
//! - `prepare`: CPU tessellation, vertex encoding and the upload decision.
//! - `encode`: the real frame's command encoding, inside the submitted pass.
//! - `cpu_submit`: frame start to `Queue::submit` returning.
//! - `completion`: frame start to the submission finishing on the device.
//!
//! Readback, PNG encoding and file I/O stay outside every endpoint.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod bench;
mod correctness;
mod evidence;

use std::path::{Path, PathBuf};
use std::time::Duration;

use gx_spike_fill::candidate::request::FillColor;
use gx_spike_fill::driver::agg::default_script;
use gx_spike_fill::driver::device::FillDevice;
use gx_spike_fill::driver::lock::{GpuLock, utc_now};
use serde::Serialize;

use crate::correctness::{CorrectnessReport, RenderContext, run_correctness};
use crate::evidence::{create_run_dir, fingerprint, source_hashes, write_json};

const WIDTH: u32 = 600;
const HEIGHT: u32 = 600;
const FILL_COLOUR: FillColor = FillColor::new(30, 120, 200, 255);
const BACKGROUND: [u8; 4] = [255, 255, 255, 0];

#[derive(Serialize)]
struct RunManifest {
    schema: &'static str,
    task: &'static str,
    utc_start: String,
    adapter: String,
    backend: String,
    device_type: String,
    driver: String,
    width: u32,
    height: u32,
    sample_count: u32,
    color_format: &'static str,
    depth_format: &'static str,
    background: [u8; 4],
    precision_budget_px: f64,
    gpu_lock: String,
    sources: Vec<evidence::SourceHash>,
}

#[derive(Serialize)]
struct ImageSummary {
    source_fingerprint: String,
    frames: usize,
    semantic_failures: Vec<String>,
    negative_controls_detected: usize,
    comparison_status: String,
    per_frame: Vec<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut run_dir = None;
    let mut reference_script = None;
    let mut skip_bench = false;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--ref" => {
                index += 1;
                reference_script = args.get(index).map(PathBuf::from);
            }
            "--skip-bench" => skip_bench = true,
            other if run_dir.is_none() => run_dir = Some(PathBuf::from(other)),
            other => {
                eprintln!("unexpected argument {other}");
                std::process::exit(2);
            }
        }
        index += 1;
    }
    let Some(run_dir) = run_dir else {
        eprintln!("usage: gx-spike-fill <run-dir> [--ref <agg-script>] [--skip-bench]");
        std::process::exit(2);
    };
    if let Err(error) = create_run_dir(&run_dir) {
        eprintln!("{error}");
        std::process::exit(2);
    }
    let script =
        reference_script.unwrap_or_else(|| default_script(Path::new(env!("CARGO_MANIFEST_DIR"))));

    let lock_path = evidence::repo_root().join("tmp/primitive-spikes/gpu.lock");
    let lock = GpuLock::acquire(&lock_path, "fill-spike", Duration::from_secs(600)).unwrap_or_else(
        |error| {
            eprintln!("gpu lock unavailable: {error:?} at {}", lock_path.display());
            std::process::exit(3);
        },
    );

    let utc_start = utc_now();
    let mut device = FillDevice::new(WIDTH, HEIGHT, BACKGROUND).expect("device");
    let info = device.adapter_info().clone();
    let manifest = RunManifest {
        schema: "gx-spike-fill-run-v1",
        task: "fill",
        utc_start,
        adapter: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: format!("{} {}", info.driver, info.driver_info),
        width: WIDTH,
        height: HEIGHT,
        sample_count: 4,
        color_format: "Rgba8Unorm",
        depth_format: "Depth32Float",
        background: BACKGROUND,
        precision_budget_px: gx_spike_fill::candidate::precision::DEFAULT_BUDGET_PX,
        gpu_lock: lock_path.display().to_string(),
        sources: source_hashes(),
    };
    write_json(&run_dir.join("run.json"), &manifest);

    let context = RenderContext {
        run_dir: &run_dir,
        script: &script,
        width: WIDTH,
        height: HEIGHT,
        colour: FILL_COLOUR,
    };
    let correctness: CorrectnessReport = run_correctness(&mut device, &context);
    let image_summary = ImageSummary {
        source_fingerprint: fingerprint(),
        frames: correctness.scenes.len(),
        semantic_failures: correctness
            .scenes
            .iter()
            .filter(|scene| scene.outcome != "PASS")
            .map(|scene| scene.name.clone())
            .collect(),
        negative_controls_detected: correctness.negative_controls_detected,
        comparison_status: "REVIEW_REQUIRED".into(),
        per_frame: correctness
            .scenes
            .iter()
            .map(|scene| scene.name.clone())
            .collect(),
    };
    write_json(&run_dir.join("images.json"), &image_summary);
    write_json(&run_dir.join("correctness.json"), &correctness);

    if !skip_bench {
        let summary = bench::run_bench(&mut device, &run_dir);
        write_json(&run_dir.join("bench.json"), &summary);
    }

    lock.release();
    println!(
        "fill spike finished: {} scenes, {} non-pass, {} negative controls",
        correctness.scenes.len(),
        image_summary.semantic_failures.len(),
        correctness.negative_controls_detected
    );
}
