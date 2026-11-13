//! Content identity for one candidate run.
//!
//! `--source-commit` is a caller-supplied label. These hashes are what bind the
//! evidence to the bytes that produced it: the product source tree, the driver
//! program tree, the driver lockfile and the scene input. Every run captures
//! them twice, before rendering and after the last write, so a source or input
//! change during the run is recorded instead of being hidden.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::util;

/// One hashed file tree.
#[derive(Debug, Clone)]
pub struct Tree {
    /// Lower-case hex SHA-256 over sorted `path\0len\0bytes` records.
    pub sha256: String,
    /// Files included.
    pub files: usize,
}

/// Product source, driver program, lockfile and input digest at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Hashed product source tree (`src-core/`).
    pub source: Tree,
    /// Hashed driver program tree (`src/` and `Cargo.toml`).
    pub program: Tree,
    /// Lower-case hex SHA-256 of the driver lockfile.
    pub lock_sha256: String,
    /// Lower-case hex SHA-256 of the scene input.
    pub input_sha256: String,
}

impl Snapshot {
    /// JSON form for `run.json`.
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "source_sha256": self.source.sha256,
            "source_files": self.source.files,
            "program_sha256": self.program.sha256,
            "program_files": self.program.files,
            "lock_sha256": self.lock_sha256,
            "input_sha256": self.input_sha256,
        })
    }

    /// Whether two snapshots name identical content.
    pub fn same_as(&self, other: &Self) -> bool {
        self.source.sha256 == other.source.sha256
            && self.program.sha256 == other.program.sha256
            && self.lock_sha256 == other.lock_sha256
            && self.input_sha256 == other.input_sha256
    }
}

/// Hash the product source, driver program, lockfile and the scene input.
///
/// # Errors
///
/// Returns I/O errors from walking or reading the trees.
pub fn snapshot(scenes: &Path) -> io::Result<Snapshot> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = fs::canonicalize(manifest.join("../../.."))?;
    let source = tree(&repo, &[repo.join("src-core")])?;
    let program = tree(&repo, &[manifest.join("src"), manifest.join("Cargo.toml")])?;
    let lock_sha256 = util::sha256(&fs::read(manifest.join("Cargo.lock"))?);
    let input_sha256 = util::sha256(&fs::read(scenes)?);
    Ok(Snapshot {
        source,
        program,
        lock_sha256,
        input_sha256,
    })
}

/// Hash every regular file under `roots`, relative to `base`.
fn tree(base: &Path, roots: &[PathBuf]) -> io::Result<Tree> {
    let mut files = Vec::new();
    for root in roots {
        collect(root, &mut files)?;
    }
    files.sort();
    let mut hasher = Sha256::new();
    for path in &files {
        let relative = path.strip_prefix(base).unwrap_or(path);
        let name = relative.to_string_lossy().replace('\\', "/");
        let bytes = fs::read(path)?;
        hasher.update(name.as_bytes());
        hasher.update(b"\0");
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(Tree {
        sha256: format!("{:x}", hasher.finalize()),
        files: files.len(),
    })
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() {
        let mut entries = fs::read_dir(path)?.collect::<io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name();
            if name == "target" || name == ".git" || name == "output" || name == "tmp" {
                continue;
            }
            collect(&entry.path(), out)?;
        }
    } else if metadata.is_file() {
        out.push(path.to_path_buf());
    }
    Ok(())
}
