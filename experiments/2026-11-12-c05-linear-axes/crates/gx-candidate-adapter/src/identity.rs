//! Content identity for one candidate run.
//!
//! Every candidate file records two captures of the same four inputs: the
//! product source manifest, the adapter sources, the `scenes.json` bytes and
//! the workspace `Cargo.lock`. One capture happens before the solve loop and
//! one after it. The adapter refuses to write a candidate when any digest
//! moves, so a written file carries `changed: false` on every provenance
//! entry.
//!
//! The product manifest is an explicit subset: the product `Cargo.toml` plus
//! the modules compiled through the `solve::axes` path. It does not freeze the
//! whole product source tree. Read-time file hashes correlate a candidate with
//! the bytes observed on disk; they cannot prove which bytes the running
//! binary was compiled from. `executable_sha256` is that correlation record
//! and nothing stronger.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::hash::sha256_hex;

/// Product package version this adapter was compiled against.
pub(crate) const PRODUCT_VERSION: &str = "0.1.0";
/// Product package name.
pub(crate) const PRODUCT_NAME: &str = "plotq-core";
/// Adapter package name.
pub(crate) const ADAPTER_NAME: &str = "gx-candidate-adapter";
/// Name of the explicit product subset hashed by this adapter.
pub(crate) const MANIFEST_SCOPE: &str = "c05_executed_subset";

/// Files whose bytes define the executed product. A missing file is an error:
/// a partial manifest would misrepresent the identity.
const PRODUCT_FILES: [&str; 16] = [
    "src-core/plotq-core/Cargo.toml",
    "src-core/plotq-core/src/lib.rs",
    "src-core/plotq-core/src/solve/mod.rs",
    "src-core/plotq-core/src/solve/axes/mod.rs",
    "src-core/plotq-core/src/solve/axes/display.rs",
    "src-core/plotq-core/src/solve/axes/error.rs",
    "src-core/plotq-core/src/solve/axes/placement.rs",
    "src-core/plotq-core/src/solve/axes/request.rs",
    "src-core/plotq-core/src/solve/axes/solution.rs",
    "src-core/plotq-core/src/solve/axes/solve.rs",
    "src-core/plotq-core/src/solve/axis/mod.rs",
    "src-core/plotq-core/src/solve/axis/error.rs",
    "src-core/plotq-core/src/solve/axis/formatter.rs",
    "src-core/plotq-core/src/solve/axis/locator.rs",
    "src-core/plotq-core/src/solve/transform/mod.rs",
    "src-core/plotq-core/src/model/mod.rs",
];

/// Files that make up this adapter.
const ADAPTER_FILES: [&str; 6] = [
    "Cargo.toml",
    "src/main.rs",
    "src/input.rs",
    "src/emit.rs",
    "src/identity.rs",
    "src/hash.rs",
];

/// One capture of every content input.
#[derive(Debug, Clone)]
pub(crate) struct Provenance {
    pub(crate) product_sha256: String,
    pub(crate) product_source_files_sha256: BTreeMap<String, String>,
    pub(crate) adapter_sha256: String,
    pub(crate) input_sha256: String,
    pub(crate) lock_sha256: String,
}

/// Hash the product manifest, the adapter sources, the input bytes and the
/// lock bytes. The caller passes the exact bytes it parsed so the recorded
/// input digest describes the document that was decoded.
pub(crate) fn capture(
    repo_root: &Path,
    manifest_dir: &Path,
    input: &[u8],
    lock: &[u8],
) -> Result<Provenance, String> {
    let product_source_files_sha256 = product_sources(repo_root)?;
    Ok(Provenance {
        product_sha256: manifest_digest(&product_source_files_sha256),
        product_source_files_sha256,
        adapter_sha256: adapter_digest(manifest_dir)?,
        input_sha256: sha256_hex(input),
        lock_sha256: sha256_hex(lock),
    })
}

/// Compare two captures item by item and name every entry that moved.
pub(crate) fn ensure_unchanged(before: &Provenance, after: &Provenance) -> Result<(), String> {
    let mut changed = Vec::new();
    if before.product_sha256 != after.product_sha256 {
        changed.push("product manifest".to_owned());
    }
    for (name, digest) in &before.product_source_files_sha256 {
        match after.product_source_files_sha256.get(name) {
            Some(other) if other == digest => {}
            Some(_) => changed.push(format!("product file {name}")),
            None => changed.push(format!("product file {name} (removed)")),
        }
    }
    for name in after.product_source_files_sha256.keys() {
        if !before.product_source_files_sha256.contains_key(name) {
            changed.push(format!("product file {name} (added)"));
        }
    }
    if before.adapter_sha256 != after.adapter_sha256 {
        changed.push("adapter sources".to_owned());
    }
    if before.input_sha256 != after.input_sha256 {
        changed.push("scenes input".to_owned());
    }
    if before.lock_sha256 != after.lock_sha256 {
        changed.push("workspace lock".to_owned());
    }
    if changed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "identity changed while the adapter was running: {}",
            changed.join(", ")
        ))
    }
}

/// Digest binding the candidate to the pre-run captures.
///
/// This is a content-correlation record: it lets a reader tie an output file
/// to the manifest, adapter sources and lock the run observed. It is not proof
/// that the executable was compiled from those exact bytes.
pub(crate) fn executable_digest(provenance: &Provenance) -> String {
    let material = format!(
        "product={}\nadapter={}\nlock={}\n",
        provenance.product_sha256, provenance.adapter_sha256, provenance.lock_sha256
    );
    sha256_hex(material.as_bytes())
}

/// Product identity block.
#[derive(Debug, Serialize)]
pub(crate) struct ProductOut {
    pub(crate) name: &'static str,
    pub(crate) version: &'static str,
    pub(crate) git_revision: Option<String>,
    pub(crate) git_dirty: Option<bool>,
    pub(crate) manifest_scope: &'static str,
    pub(crate) source_files_sha256: BTreeMap<String, String>,
}

impl ProductOut {
    pub(crate) fn from_provenance(provenance: &Provenance) -> Self {
        Self {
            name: PRODUCT_NAME,
            version: PRODUCT_VERSION,
            git_revision: None,
            git_dirty: None,
            manifest_scope: MANIFEST_SCOPE,
            source_files_sha256: provenance.product_source_files_sha256.clone(),
        }
    }
}

/// Adapter identity block.
#[derive(Debug, Serialize)]
pub(crate) struct AdapterOut {
    pub(crate) name: &'static str,
    pub(crate) version: &'static str,
    pub(crate) source_sha256: String,
}

impl AdapterOut {
    pub(crate) fn from_provenance(provenance: &Provenance) -> Self {
        Self {
            name: ADAPTER_NAME,
            version: env!("CARGO_PKG_VERSION"),
            source_sha256: provenance.adapter_sha256.clone(),
        }
    }
}

/// Hash every product source file and verify the manifest version.
fn product_sources(repo_root: &Path) -> Result<BTreeMap<String, String>, String> {
    let manifest = read(repo_root, "src-core/plotq-core/Cargo.toml")?;
    let manifest_text = String::from_utf8_lossy(&manifest);
    let version_line = format!("version = \"{PRODUCT_VERSION}\"");
    if !manifest_text.contains(&version_line) {
        return Err(format!(
            "product manifest does not declare {version_line}; update PRODUCT_VERSION"
        ));
    }

    let mut sources = BTreeMap::new();
    for relative in PRODUCT_FILES {
        let digest = sha256_hex(&read(repo_root, relative)?);
        sources.insert(relative.to_owned(), digest);
    }
    Ok(sources)
}

/// Hash this adapter's own source files into one digest.
fn adapter_digest(manifest_dir: &Path) -> Result<String, String> {
    let mut entries = BTreeMap::new();
    for relative in ADAPTER_FILES {
        let bytes = fs::read(manifest_dir.join(relative))
            .map_err(|error| format!("failed to read adapter file {relative}: {error}"))?;
        entries.insert(relative.to_owned(), sha256_hex(&bytes));
    }
    Ok(manifest_digest(&entries))
}

/// Stable digest over a name-to-digest map. The comparator recomputes the same
/// canonical form, so a hand-edited map cannot keep a matching digest.
pub(crate) fn manifest_digest(entries: &BTreeMap<String, String>) -> String {
    let mut buffer = String::new();
    for (name, digest) in entries {
        buffer.push_str(name);
        buffer.push('=');
        buffer.push_str(digest);
        buffer.push('\n');
    }
    sha256_hex(buffer.as_bytes())
}

fn read(root: &Path, relative: &str) -> Result<Vec<u8>, String> {
    let path = root.join(relative);
    fs::read(&path).map_err(|error| format!("failed to read {}: {error}", path.display()))
}
