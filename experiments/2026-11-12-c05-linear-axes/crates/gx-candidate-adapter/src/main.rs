//! Thin C05 candidate adapter over [`matplotlib_gx_core::solve::axes`].
//!
//! ```text
//! scenes.json ──decode──> AxesRequest ──solve_axes──> AxesSolution
//!                                                         │
//!                                             product output only
//!                                                         ▼
//!                                                  candidate.json
//! ```
//!
//! The adapter owns no locator, formatter, DPI or placement logic. It forwards
//! every `LabelStyle` switch (`power_limits`, `offset_threshold`, `scientific`,
//! offset mode, Unicode minus) and every `TickStyle` value unchanged, so the
//! candidate file reports only configuration the product actually executed.
//! Point-space values cross into pixels exactly once, inside
//! `AxesRequest::new`.
//!
//! Product, adapter, input and lock digests are captured before the solve loop
//! and again after it; any difference aborts the run before an output file is
//! written. Build with `cargo build --locked` so the lock the adapter hashes is
//! the lock Cargo resolved.
//!
//! Usage:
//!   gx-candidate-adapter --scenes <path> --output <path> [--overwrite]
//!
//! Exit codes: 0 written, 1 usage, IO, identity or solve failure.

mod emit;
mod hash;
mod identity;
mod input;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use matplotlib_gx_core::solve::axes::solve_axes;
use serde::Serialize;
use serde_json::Value;

use crate::input::{
    AdapterError, SCHEMA_VERSION, SUITE_ID, SceneFile, SceneInput, apply_overrides, axes_error,
    build_request, raw_scenes,
};

const GENERATED_BY: &str = "gx-candidate-adapter";

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args = Args::parse()?;
    if args.help {
        print_usage();
        return Ok(());
    }
    if args.output.exists() && !args.overwrite {
        return Err(format!(
            "{} already exists; pass --overwrite to replace it",
            args.output.display()
        ));
    }

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let experiment_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "adapter manifest directory has no workspace root".to_owned())?;
    let repo_root = experiment_root
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "experiment workspace has no repository root".to_owned())?;

    let input_bytes = fs::read(&args.scenes)
        .map_err(|error| format!("failed to read {}: {error}", args.scenes.display()))?;
    let lock_path = experiment_root.join("Cargo.lock");
    let lock_bytes = fs::read(&lock_path)
        .map_err(|error| format!("failed to read {}: {error}", lock_path.display()))?;
    let before = identity::capture(repo_root, manifest_dir, &input_bytes, &lock_bytes)?;

    let root: Value = serde_json::from_slice(&input_bytes)
        .map_err(|error| format!("failed to parse {}: {error}", args.scenes.display()))?;
    let file: SceneFile = serde_json::from_value(root.clone())
        .map_err(|error| format!("input schema decode failed: {error}"))?;
    if file.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "input schema version {} is not {SCHEMA_VERSION}",
            file.schema_version
        ));
    }
    if file.suite_id != SUITE_ID {
        return Err(format!("input suite {} is not {SUITE_ID}", file.suite_id));
    }

    let raw = raw_scenes(&root).map_err(|error| error.message)?;

    let mut scenes = Vec::with_capacity(file.scenes.len());
    for scene in &file.scenes {
        scenes.push(solve_scene(scene, &file.frozen)?);
    }

    let mut rejections = Vec::with_capacity(file.rejects.len());
    for case in &file.rejects {
        let base = raw.get(&case.base_scene_id).ok_or_else(|| {
            format!(
                "reject {} references missing base scene {}",
                case.id, case.base_scene_id
            )
        })?;
        let document = apply_overrides(base, &case.overrides)
            .map_err(|error| format!("reject {}: {}", case.id, error.message))?;
        let scene: SceneInput = serde_json::from_value(document)
            .map_err(|error| format!("reject {} does not decode as a scene: {error}", case.id))?;
        let observed = reject_outcome(&scene, &file.frozen)
            .map_err(|error| format!("reject {}: {}", case.id, error.message))?;
        let observed = observed.ok_or_else(|| {
            format!(
                "reject {} was accepted by the product; expected {}",
                case.id, case.reject
            )
        })?;
        if observed != case.reject {
            return Err(format!(
                "reject {} expected category {}, the product produced {}",
                case.id, case.reject, observed
            ));
        }
        rejections.push(RejectOut {
            id: case.id.clone(),
            category: case.reject.clone(),
            detail: Some(format!("rejected as {observed}")),
        });
    }

    let input_after = fs::read(&args.scenes)
        .map_err(|error| format!("failed to re-read {}: {error}", args.scenes.display()))?;
    let lock_after = fs::read(&lock_path)
        .map_err(|error| format!("failed to re-read {}: {error}", lock_path.display()))?;
    let after = identity::capture(repo_root, manifest_dir, &input_after, &lock_after)?;
    identity::ensure_unchanged(&before, &after)?;

    let solved_count =
        u32::try_from(scenes.len()).map_err(|_| "scene count exceeds u32".to_owned())?;
    let rejection_count =
        u32::try_from(rejections.len()).map_err(|_| "rejection count exceeds u32".to_owned())?;

    let mut units = BTreeMap::new();
    units.insert("display", "physical_pixels_bottom_left_y_up");
    units.insert("data", "f64_axis_units");
    units.insert("points", "pt*dpi/72");

    let candidate = CandidateOut {
        schema_version: SCHEMA_VERSION,
        suite_id: file.suite_id.clone(),
        generated_by: GENERATED_BY,
        identity: IdentityOut {
            suite_id: file.suite_id.clone(),
            scenes_sha256: before.input_sha256.clone(),
            implementation: ImplementationOut {
                name: "gx-c05-linear-axes",
                revision: format!(
                    "adapter {} product-src {}",
                    env!("CARGO_PKG_VERSION"),
                    &before.product_sha256[..16]
                ),
                notes: Some("thin adapter over solve::axes; no placement math".to_owned()),
            },
            product: identity::ProductOut::from_provenance(&before),
            adapter: identity::AdapterOut::from_provenance(&before),
            lock_sha256: before.lock_sha256.clone(),
            executable_sha256: identity::executable_digest(&before),
            provenance: ProvenanceOut::observed(&before, &after),
            runtime_checks: RuntimeChecksOut {
                solved_scenes: solved_count,
                rejections: rejection_count,
            },
            units,
        },
        scenes,
        rejections,
    };

    if let Some(parent) = args.output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|error| format!("failed to create {}: {error}", parent.display()))?;
    }
    let rendered = serde_json::to_string_pretty(&candidate)
        .map_err(|error| format!("failed to encode candidate: {error}"))?;
    fs::write(&args.output, format!("{rendered}\n"))
        .map_err(|error| format!("failed to write {}: {error}", args.output.display()))?;

    println!(
        "wrote {}: {} solved, {} rejections, input {}",
        args.output.display(),
        solved_count,
        rejection_count,
        &before.input_sha256[..12]
    );
    Ok(())
}

fn solve_scene(scene: &SceneInput, frozen: &input::Frozen) -> Result<emit::SceneOut, String> {
    let request = build_request(scene, frozen)
        .map_err(|error| format!("scene {}: {}", scene.id, error.message))?;
    let solution = solve_axes(&request)
        .map_err(|error| format!("scene {} failed to solve: {error}", scene.id))?;
    emit::scene_out(scene, &request, &solution)
        .map_err(|error| format!("scene {} output: {error}", scene.id))
}

/// Run one reject fixture and report the category the product produced, or
/// `None` when the product accepted the mutated scene.
fn reject_outcome(
    scene: &SceneInput,
    frozen: &input::Frozen,
) -> Result<Option<&'static str>, AdapterError> {
    let request = match build_request(scene, frozen) {
        Ok(request) => request,
        Err(error) => {
            return error.category.map(Some).ok_or(error);
        }
    };
    match solve_axes(&request) {
        Ok(_) => Ok(None),
        Err(error) => {
            let mapped = axes_error(error);
            mapped.category.map(Some).ok_or(mapped)
        }
    }
}

/// One candidate file as the comparator schema expects it.
#[derive(Serialize)]
struct CandidateOut {
    schema_version: u32,
    suite_id: String,
    generated_by: &'static str,
    identity: IdentityOut,
    scenes: Vec<emit::SceneOut>,
    rejections: Vec<RejectOut>,
}

#[derive(Serialize)]
struct IdentityOut {
    suite_id: String,
    scenes_sha256: String,
    implementation: ImplementationOut,
    product: identity::ProductOut,
    adapter: identity::AdapterOut,
    lock_sha256: String,
    executable_sha256: String,
    provenance: ProvenanceOut,
    runtime_checks: RuntimeChecksOut,
    units: BTreeMap<&'static str, &'static str>,
}

/// Before and after captures of all four content inputs.
#[derive(Serialize)]
struct ProvenanceOut {
    product_sha256: ProvenancePairOut,
    adapter_sha256: ProvenancePairOut,
    input_sha256: ProvenancePairOut,
    lock_sha256: ProvenancePairOut,
}

impl ProvenanceOut {
    fn observed(before: &identity::Provenance, after: &identity::Provenance) -> Self {
        Self {
            product_sha256: ProvenancePairOut::new(&before.product_sha256, &after.product_sha256),
            adapter_sha256: ProvenancePairOut::new(&before.adapter_sha256, &after.adapter_sha256),
            input_sha256: ProvenancePairOut::new(&before.input_sha256, &after.input_sha256),
            lock_sha256: ProvenancePairOut::new(&before.lock_sha256, &after.lock_sha256),
        }
    }
}

#[derive(Serialize)]
struct ProvenancePairOut {
    before: String,
    after: String,
    changed: bool,
}

impl ProvenancePairOut {
    fn new(before: &str, after: &str) -> Self {
        Self {
            before: before.to_owned(),
            after: after.to_owned(),
            changed: before != after,
        }
    }
}

#[derive(Serialize)]
struct ImplementationOut {
    name: &'static str,
    revision: String,
    notes: Option<String>,
}

#[derive(Serialize)]
struct RuntimeChecksOut {
    solved_scenes: u32,
    rejections: u32,
}

#[derive(Serialize)]
struct RejectOut {
    id: String,
    category: String,
    detail: Option<String>,
}

struct Args {
    scenes: PathBuf,
    output: PathBuf,
    overwrite: bool,
    help: bool,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut scenes = None;
        let mut output = None;
        let mut overwrite = false;
        let mut help = false;
        let mut arguments = env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--scenes" => scenes = Some(next_value(&mut arguments, "--scenes")?),
                "--output" => output = Some(next_value(&mut arguments, "--output")?),
                "--overwrite" => overwrite = true,
                "--help" | "-h" => help = true,
                other => return Err(format!("unknown argument {other}")),
            }
        }
        if help {
            return Ok(Self {
                scenes: PathBuf::new(),
                output: PathBuf::new(),
                overwrite,
                help,
            });
        }
        Ok(Self {
            scenes: scenes.ok_or_else(|| "missing required flag --scenes".to_owned())?,
            output: output.ok_or_else(|| "missing required flag --output".to_owned())?,
            overwrite,
            help,
        })
    }
}

fn next_value(arguments: &mut impl Iterator<Item = String>, flag: &str) -> Result<PathBuf, String> {
    arguments
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| format!("flag {flag} has no value"))
}

fn print_usage() {
    println!(
        "gx-candidate-adapter: thin C05 candidate over matplotlib-gx-core solve::axes\n\
         \n\
         --scenes <path> --output <path> [--overwrite]\n\
         \n\
         Exit codes: 0 written, 1 usage, IO, identity or solve failure."
    );
}
