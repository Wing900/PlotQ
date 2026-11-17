//! Thin C06 candidate adapter over [`matplotlib_gx_core::text::TextService`].
//!
//! ```text
//! scenes.json ──decode──> TextStyle ──TextService::measure──> ShapedText
//!                                                                │
//!                                                    product output only
//!                                                                ▼
//!                                                         candidate.json
//! ```
//!
//! The adapter owns no font system, shaper, rasterizer or metric logic. It
//! forwards every `TextStyle` field unchanged and reads the product's
//! `ShapedText` for glyphs, metrics, ink bounds, cache status and font
//! identity. Point-space values cross into pixels exactly once, inside
//! `TextStyle::physical_px`.
//!
//! Product, adapter, input, lock and font-manifest digests are captured before
//! the measure loop and again after it; any difference aborts the run before
//! an output file is written.
//!
//! The font manifest path comes from `frozen.font_manifest_path` inside the
//! scenes file; there is no separate manifest flag.
//!
//! Usage:
//!   gx-text-candidate-adapter --scenes <path> --output <path> [--overwrite]
//!
//! Exit codes: 0 written, 1 usage, IO, identity or product failure.

mod emit;
mod hash;
mod identity;
mod input;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use serde::Serialize;

use crate::input::{
    SCHEMA_VERSION, SUITE_ID, SceneFile, SceneInput, apply_overrides, build_style, raw_scenes,
    reject_outcome,
};

const GENERATED_BY: &str = "gx-text-candidate-adapter";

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

    let root: serde_json::Value = serde_json::from_slice(&input_bytes)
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

    let (font_manifest, manifest_bytes) =
        input::build_font_manifest(repo_root, &file.frozen).map_err(|e| e.message)?;

    let before = identity::capture(
        repo_root,
        manifest_dir,
        &input_bytes,
        &lock_bytes,
        &manifest_bytes,
    )?;

    let mut service = input::build_text_service(&font_manifest).map_err(|e| e.message)?;

    let raw = raw_scenes(&root).map_err(|error| error.message)?;

    let font_revision = service.font_revision();

    let mut scenes = Vec::with_capacity(file.scenes.len());
    for scene in &file.scenes {
        scenes.push(measure_scene(
            scene,
            &file.frozen,
            &mut service,
            font_revision,
        )?);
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
        let observed = reject_outcome(&scene, &file.frozen, &mut service)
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
    let manifest_after = fs::read(input::manifest_path(repo_root, &file.frozen))
        .map_err(|error| format!("failed to re-read font manifest: {error}"))?;
    let after = identity::capture(
        repo_root,
        manifest_dir,
        &input_after,
        &lock_after,
        &manifest_after,
    )?;
    identity::ensure_unchanged(&before, &after)?;

    let solved_count =
        u32::try_from(scenes.len()).map_err(|_| "scene count exceeds u32".to_owned())?;
    let rejection_count =
        u32::try_from(rejections.len()).map_err(|_| "rejection count exceeds u32".to_owned())?;

    let shape_stats = service.shape_stats();
    let raster_stats = service.raster_stats();

    let mut units = BTreeMap::new();
    units.insert("display", "physical_pixels_bottom_left_y_up");
    units.insert("points", "pt*dpi/72");

    let candidate = CandidateOut {
        schema_version: SCHEMA_VERSION,
        suite_id: file.suite_id.clone(),
        generated_by: GENERATED_BY,
        identity: IdentityOut {
            suite_id: file.suite_id.clone(),
            scenes_sha256: before.input_sha256.clone(),
            manifest_sha256: before.manifest_sha256.clone(),
            implementation: ImplementationOut {
                name: "gx-c06-text-labels",
                revision: format!(
                    "adapter {} product-src {}",
                    env!("CARGO_PKG_VERSION"),
                    &before.product_sha256[..16]
                ),
                notes: Some("thin adapter over text::TextService; no shaping math".to_owned()),
            },
            product: identity::ProductOut::from_provenance(&before),
            adapter: identity::AdapterOut::from_provenance(&before),
            lock_sha256: before.lock_sha256.clone(),
            executable_sha256: identity::executable_digest(&before),
            provenance: ProvenanceOut::observed(&before, &after),
            runtime_checks: RuntimeChecksOut {
                measured_labels: solved_count,
                rejections: rejection_count,
                shape_cache_hits: shape_stats.hits,
                shape_cache_misses: shape_stats.misses,
                shape_cache_evictions: shape_stats.evictions,
                raster_cache_hits: raster_stats.hits,
                raster_cache_misses: raster_stats.misses,
                raster_cache_evictions: raster_stats.evictions,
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
        "wrote {}: {} measured, {} rejections, input {}",
        args.output.display(),
        solved_count,
        rejection_count,
        &before.input_sha256[..12]
    );
    Ok(())
}

fn measure_scene(
    scene: &SceneInput,
    frozen: &input::Frozen,
    service: &mut matplotlib_gx_core::text::TextService,
    font_revision: u64,
) -> Result<emit::SceneOut, String> {
    let style = build_style(scene, frozen)
        .map_err(|error| format!("scene {}: {}", scene.id, error.message))?;
    let shaping_before = service.shaping_calls();
    let layout = service
        .measure(&scene.text, style)
        .map_err(|error| format!("scene {} failed to measure: {error}", scene.id))?;
    let shaping_after = service.shaping_calls();
    emit::scene_out(scene, &layout, font_revision, shaping_before, shaping_after)
        .map_err(|error| format!("scene {} output: {error}", scene.id))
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
    manifest_sha256: String,
    implementation: ImplementationOut,
    product: identity::ProductOut,
    adapter: identity::AdapterOut,
    lock_sha256: String,
    executable_sha256: String,
    provenance: ProvenanceOut,
    runtime_checks: RuntimeChecksOut,
    units: BTreeMap<&'static str, &'static str>,
}

/// Before and after captures of all five content inputs.
#[derive(Serialize)]
struct ProvenanceOut {
    product_sha256: ProvenancePairOut,
    adapter_sha256: ProvenancePairOut,
    input_sha256: ProvenancePairOut,
    lock_sha256: ProvenancePairOut,
    manifest_sha256: ProvenancePairOut,
}

impl ProvenanceOut {
    fn observed(before: &identity::Provenance, after: &identity::Provenance) -> Self {
        Self {
            product_sha256: ProvenancePairOut::new(&before.product_sha256, &after.product_sha256),
            adapter_sha256: ProvenancePairOut::new(&before.adapter_sha256, &after.adapter_sha256),
            input_sha256: ProvenancePairOut::new(&before.input_sha256, &after.input_sha256),
            lock_sha256: ProvenancePairOut::new(&before.lock_sha256, &after.lock_sha256),
            manifest_sha256: ProvenancePairOut::new(
                &before.manifest_sha256,
                &after.manifest_sha256,
            ),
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
    measured_labels: u32,
    rejections: u32,
    shape_cache_hits: u64,
    shape_cache_misses: u64,
    shape_cache_evictions: u64,
    raster_cache_hits: u64,
    raster_cache_misses: u64,
    raster_cache_evictions: u64,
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
        "gx-text-candidate-adapter: thin C06 candidate over matplotlib-gx-core text::TextService\n\
         \n\
         --scenes <path> --output <path> [--overwrite]\n\
         \n\
         Exit codes: 0 written, 1 usage, IO, identity or product failure."
    );
}
