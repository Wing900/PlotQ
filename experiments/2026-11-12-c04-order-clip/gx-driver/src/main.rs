//! PlotQ candidate entry for the C04 order/clip image scenes.
//!
//! Usage:
//!
//! ```text
//! c04-order-clip-driver <image-scenes.json> <run-dir> --source-commit <sha>
//! ```
//!
//! `<run-dir>` is created when missing; every output file is create-new, so a
//! second run into the same directory fails instead of overwriting evidence.
//! The official Agg entry writes `reference/` first, this driver writes
//! `candidate/`, and the comparison entry reads both.
//!
//! This binary performs no comparison and freezes no threshold. It records the
//! renderer identity, the resolved order and scissor for every slot, the
//! prepare statistics and the SHA-256 of every image it writes.

mod identity;
mod logical;
mod render;
mod scene;
mod util;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::scene::{Document, EXPECTED_SCHEMA, error};
use crate::util::Result;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("error: {cause}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let options = Options::parse()?;
    let bytes = fs::read(&options.scenes)?;
    let input_sha256 = util::sha256(&bytes);
    let before = identity::snapshot(&options.scenes)?;
    if before.input_sha256 != input_sha256 {
        return Err(error(
            "scene input changed between the first read and the identity snapshot",
        ));
    }
    let document: Document = serde_json::from_slice(&bytes)?;
    if document.schema != EXPECTED_SCHEMA {
        return Err(error(format!(
            "unsupported scene schema {}, expected {EXPECTED_SCHEMA}",
            document.schema
        )));
    }
    if document.scenes.is_empty() {
        return Err(error("scene file has no scenes"));
    }

    let candidate_root = options.run.join("candidate");
    if candidate_root.join("run.json").exists() {
        return Err(error(format!(
            "{} already holds a candidate run; use a new run directory",
            candidate_root.display()
        )));
    }
    fs::create_dir_all(&candidate_root)?;

    let mut scenes = Vec::with_capacity(document.scenes.len());
    let mut images = 0usize;
    let mut logical = 0usize;
    for entry in &document.scenes {
        if entry.image {
            scenes.push(render::render_scene(
                entry,
                &options.run,
                &options.source_commit,
                &input_sha256,
            )?);
            images += entry.frames.len();
        } else {
            let record = logical::run_logical(entry)?;
            let path = candidate_root
                .join("logical")
                .join(format!("{}.json", entry.name));
            util::write_json(&path, &record)?;
            scenes.push(serde_json::json!({
                "scene": entry.name,
                "requirement": entry.requirement,
                "image": false,
                "record": format!("candidate/logical/{}.json", entry.name),
            }));
            logical += entry.logical_cases.len();
        }
    }

    let after = identity::snapshot(&options.scenes)?;
    let verified = if before.same_as(&after) {
        "unchanged"
    } else {
        "changed"
    };
    let record = serde_json::json!({
        "schema": "gx.c04.order_clip.candidate/2",
        "status": "REVIEW_REQUIRED",
        "scope": "PlotQ offscreen ordered clipped frames; no threshold is frozen and no comparison is performed here",
        "crate": env!("CARGO_PKG_NAME"),
        "crate_version": env!("CARGO_PKG_VERSION"),
        "source_commit": options.source_commit,
        "source_identity": {
            "kind": "content-tree/1",
            "commit_label": options.source_commit,
            "commit_label_role": "caller-supplied label; the working tree may be uncommitted, so these content hashes identify what was compiled",
            "before": before.json(),
            "after": after.json(),
            "verified": verified,
        },
        "executable_sha256": util::sha256(&fs::read(env::current_exe()?)?),
        "scenes_path": options.scenes.display().to_string(),
        "scenes_sha256": input_sha256,
        "run_dir": options.run.display().to_string(),
        "image_frames": images,
        "logical_cases": logical,
        "scenes": scenes,
    });
    util::write_json(&candidate_root.join("run.json"), &record)?;
    println!(
        "wrote {images} candidate image(s) and {logical} logical case(s) under {}",
        candidate_root.display()
    );
    if verified == "changed" {
        return Err(error(
            "source, lockfile or scene input changed during the run; this evidence is not bound to one content identity",
        ));
    }
    Ok(())
}

struct Options {
    scenes: PathBuf,
    run: PathBuf,
    source_commit: String,
}

impl Options {
    fn parse() -> Result<Self> {
        let mut scenes: Option<PathBuf> = None;
        let mut run: Option<PathBuf> = None;
        let mut source_commit: Option<String> = None;
        let mut arguments = env::args_os().skip(1);
        while let Some(argument) = arguments.next() {
            if argument == "--source-commit" {
                let value = arguments
                    .next()
                    .ok_or_else(|| error("--source-commit needs a value"))?;
                source_commit = Some(require_commit(&value)?);
                continue;
            }
            if scenes.is_none() {
                scenes = Some(PathBuf::from(argument));
            } else if run.is_none() {
                run = Some(PathBuf::from(argument));
            } else {
                return Err(error(format!(
                    "unexpected extra argument {}",
                    Path::new(&argument).display()
                )));
            }
        }
        let commit = source_commit.ok_or_else(|| {
            error("--source-commit <sha> is required; identity is never inferred")
        })?;
        Ok(Self {
            scenes: scenes.ok_or_else(|| error("missing <image-scenes.json>"))?,
            run: run.ok_or_else(|| error("missing <run-dir>"))?,
            source_commit: commit,
        })
    }
}

fn require_commit(value: &std::ffi::OsStr) -> Result<String> {
    let text = value
        .to_str()
        .ok_or_else(|| error("--source-commit must be ASCII"))?;
    if text.len() != 40 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(error(format!(
            "--source-commit must be a 40-character hex commit, got {text}"
        )));
    }
    Ok(text.to_ascii_lowercase())
}
