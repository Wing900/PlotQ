//! Evidence plumbing: source hashing, JSON writing, PNG output and the run
//! directory layout.
//!
//! The fingerprint here is the audit's own formula: SHA-256 over the UTF-8 JSON
//! of the sorted source manifest with compact separators. `tools/gx-spike-audit`
//! recomputes it from `source_manifest` and compares it against the value
//! `images.json` and `bench.json` carry, so a stale evidence file fails the
//! audit instead of being silently accepted.

use std::path::{Path, PathBuf};

use gx_spike_fill::candidate::request::FillError;
use gx_spike_fill::png::encode_png;
use serde::Serialize;
use sha2::{Digest, Sha256};

/// One file's path and digest, relative to the repository root.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SourceHash {
    /// Repository-relative path with forward slashes.
    pub path: String,
    /// Lowercase hex SHA-256 of the file bytes.
    pub sha256: String,
}

/// Repository root, three levels above the crate manifest directory.
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

/// Hash one file relative to `repo`.
pub fn hash_file(path: &Path, repo: &Path) -> SourceHash {
    let bytes = std::fs::read(path).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let relative = path
        .strip_prefix(repo)
        .map(|value| value.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.display().to_string());
    SourceHash {
        path: relative,
        sha256: format!("{:x}", hasher.finalize()),
    }
}

/// Every source file the audit tracks, sorted by path.
pub fn source_hashes() -> Vec<SourceHash> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = repo_root();
    let mut files = Vec::new();
    collect_files(&root.join("src"), &mut files);
    collect_files(&root.join("tests"), &mut files);
    files.push(root.join("Cargo.toml"));
    files.push(root.join("Cargo.lock"));
    files.push(root.join("agg_reference.py"));
    for product in [
        "src-core/plotq-core/src/render/core/target/contract.rs",
        "src-core/plotq-core/src/render/core/target/export.rs",
        "src-core/plotq-core/src/render/backends/offscreen/depth/route.rs",
        "src-core/plotq-core/src/render/primitives/stroke/instanced/classify.rs",
        "src-core/plotq-core/src/render/primitives/stroke/pipeline.rs",
        "src-core/plotq-core/src/render/primitives/instanced.wgsl",
    ] {
        let path = repo.join(product);
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    let mut entries: Vec<SourceHash> = files.iter().map(|path| hash_file(path, &repo)).collect();
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    entries.dedup_by(|left, right| left.path == right.path);
    entries
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}

/// The audit's source fingerprint over the current files on disk.
pub fn fingerprint() -> String {
    let sources = source_hashes();
    let mut payload = String::from("[");
    for (index, source) in sources.iter().enumerate() {
        if index > 0 {
            payload.push(',');
        }
        payload.push_str(&format!(
            "{{\"path\":{},\"sha256\":{}}}",
            json_string(&source.path),
            json_string(&source.sha256)
        ));
    }
    payload.push(']');
    let mut hasher = Sha256::new();
    hasher.update(payload.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Write one JSON document with stable pretty formatting.
pub fn write_json<T: Serialize>(path: &Path, value: &T) {
    let text = serde_json::to_string_pretty(value).expect("serialize");
    std::fs::write(path, text).expect("write json");
}

/// Write one PNG triple member and return its run-relative path.
pub fn write_png(
    run_dir: &Path,
    width: u32,
    height: u32,
    scene: &str,
    kind: &str,
    rgba: &[u8],
) -> Result<String, FillError> {
    let bytes = encode_png(width, height, rgba)
        .map_err(|error| FillError::Pipeline(format!("png: {error}")))?;
    let relative = format!("images/{scene}-{kind}.png");
    std::fs::write(run_dir.join(&relative), bytes)
        .map_err(|error| FillError::Pipeline(format!("write png: {error}")))?;
    Ok(relative)
}

/// Create a run directory that must not already exist.
///
/// # Errors
///
/// The error names the directory when it already exists, so an evidence run can
/// never overwrite a previous one.
pub fn create_run_dir(run_dir: &Path) -> Result<(), String> {
    if run_dir.exists() {
        return Err(format!(
            "run directory {} already exists",
            run_dir.display()
        ));
    }
    std::fs::create_dir_all(run_dir.join("images")).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(run_dir.join("bench")).map_err(|error| error.to_string())?;
    Ok(())
}
