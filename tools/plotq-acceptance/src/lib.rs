//! Typed, conservative acceptance decisions for PlotQ development evidence.

pub mod c04;
mod evidence;
mod gpu_line;
mod performance;
pub mod resource_exec;
mod resources;
mod runner;
mod standard;

pub use evidence::evaluate;
pub use gpu_line::validate_inputs as validate_gpu_line_inputs;

/// Whether a profile is served by the GPU line image/benchmark adapter.
pub fn is_gpu_line_profile(id: &str) -> bool {
    gpu_line::supports_profile(id)
}
pub use runner::{ExecutionFlags, run};
pub use standard::*;

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Fallible acceptance operations; CLI maps configuration and internal errors.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Gate states; absence of evidence can never be silently promoted to success.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    /// All required evidence satisfies the frozen standard.
    Pass,
    /// A hard condition is violated.
    Fail,
    /// Review, approval or threshold calibration remains outstanding.
    ReviewRequired,
    /// Required execution or evidence is missing.
    NotRun,
    /// Required support is explicitly unavailable.
    Unsupported,
}

impl Status {
    /// Stable process exit code for an actual evaluation.
    pub fn exit_code(self) -> i32 {
        match self {
            Self::Pass => 0,
            Self::Fail => 1,
            Self::ReviewRequired => 2,
            Self::NotRun => 3,
            Self::Unsupported => 4,
        }
    }
}

/// One independently reported gate decision.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateOutcome {
    /// Stable gate identifier.
    pub id: String,
    /// Whether this gate participates in overall acceptance.
    pub required: bool,
    /// Actual gate state.
    pub status: Status,
    /// Human-readable evidence limitations and failures.
    pub details: Vec<String>,
}

/// Combine required gates with hard-failure precedence.
///
/// Empty required sets are invalid. Optional gates remain visible but do not
/// redefine the frozen scope. NOT_RUN wins over UNSUPPORTED when both occur.
pub fn aggregate(gates: &[GateOutcome]) -> Result<Status> {
    let required: Vec<_> = gates.iter().filter(|gate| gate.required).collect();
    if required.is_empty() {
        return Err("at least one required gate must be declared".into());
    }
    for status in [
        Status::Fail,
        Status::ReviewRequired,
        Status::NotRun,
        Status::Unsupported,
    ] {
        if required.iter().any(|gate| gate.status == status) {
            return Ok(status);
        }
    }
    Ok(Status::Pass)
}

/// A hashed file participating in provenance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileIdentity {
    /// Path relative to its declared source/evidence root.
    pub path: String,
    /// SHA-256 of original file bytes.
    pub sha256: String,
}

/// Aggregate report; COMPLETED evaluation and PASS acceptance remain distinct.
#[derive(Debug, Serialize)]
pub struct AcceptanceReport {
    /// Report schema version.
    pub schema_version: u32,
    /// Standard identifier and revision.
    pub standard_id: String,
    /// Capability scope; engineering-only PASS never implies image acceptance.
    pub scope: String,
    /// SHA-256 of the exact standard JSON.
    pub standard_sha256: String,
    /// Standard revision.
    pub revision: String,
    /// Actual aggregate gate state.
    pub status: Status,
    /// Every configured gate outcome.
    pub gates: Vec<GateOutcome>,
    /// Files actually read as evidence.
    pub evidence_files: Vec<FileIdentity>,
    /// Current source tree content identity.
    pub source_files: Vec<FileIdentity>,
    /// Separates producer source identity from the tree evaluating it today.
    pub evidence_source: serde_json::Value,
    /// Named limitations, including unimplemented runners.
    pub limitations: Vec<String>,
}

/// Hash original bytes; paths and environment secrets are never expanded.
pub fn sha256(path: &Path) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

/// Hash text source after Git-style CRLF-to-LF normalization.
///
/// Source and standard identity must be stable across Windows checkouts with
/// autocrlf and LF checkouts. Raw input/evidence/log hashes continue to use
/// [`sha256`].
pub fn canonical_sha256(path: &Path) -> Result<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(normalize_text_bytes(&fs::read(path)?))
    ))
}

fn normalize_text_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut normalized = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            index += 1;
        }
        normalized.push(bytes[index]);
        index += 1;
    }
    normalized
}

/// Refuse replacement of an existing output directory.
pub fn fresh_output(path: &Path) -> Result<()> {
    if path.exists() {
        return Err(format!("output already exists: {}", path.display()).into());
    }
    fs::create_dir(path)?;
    Ok(())
}

/// Save a machine-readable decision and concise human summary into a fresh dir.
pub fn write_report(report: &AcceptanceReport, output: &Path) -> Result<()> {
    use std::io::Write;
    let mut json = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join("acceptance.json"))?;
    json.write_all(&serde_json::to_vec_pretty(report)?)?;
    let mut markdown = format!(
        "# PlotQ acceptance\n\nStandard: {} / {}\n\nScope: {}\n\nStatus: {:?}\n\n",
        report.standard_id, report.revision, report.scope, report.status
    );
    for gate in &report.gates {
        markdown.push_str(&format!(
            "- {}: {:?} (required={})\n",
            gate.id, gate.status, gate.required
        ));
        for detail in &gate.details {
            markdown.push_str(&format!("  - {}\n", detail.replace(['\r', '\n'], " ")));
        }
    }
    for limitation in &report.limitations {
        markdown.push_str(&format!("\n{}\n", limitation));
    }
    let mut summary = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join("summary.md"))?;
    summary.write_all(markdown.as_bytes())?;
    Ok(())
}

/// Hash relevant checked-in source/config inputs, excluding generated output.
pub fn source_identity(root: &Path) -> Result<Vec<FileIdentity>> {
    fn collect(root: &Path, path: &Path, files: &mut Vec<FileIdentity>) -> Result<()> {
        if path.symlink_metadata()?.file_type().is_symlink() {
            return Err("source symlinks are outside initial provenance scope".into());
        }
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                collect(root, &entry?.path(), files)?;
            }
        } else if matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("rs" | "toml" | "py" | "wgsl" | "lock" | "json")
        ) {
            files.push(FileIdentity {
                path: path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/"),
                sha256: canonical_sha256(path)?,
            });
        }
        Ok(())
    }
    let mut files = Vec::new();
    for relative in [
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "src-core",
        "tools/plotq-acceptance",
        "acceptance/standards",
        "experiments",
        "tests",
    ] {
        let path = root.join(relative);
        if path.exists() {
            collect(root, &path, &mut files)?;
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Hash a sorted source inventory to associate executions with exact content.
pub fn inventory_hash(files: &[FileIdentity]) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(files)?)))
}

#[cfg(test)]
mod tests {
    use super::normalize_text_bytes;

    #[test]
    fn canonical_text_hash_normalizes_crlf() {
        assert_eq!(normalize_text_bytes(b"a\r\nb\r\n"), b"a\nb\n");
    }

    #[test]
    fn canonical_text_hash_preserves_lone_cr() {
        assert_eq!(normalize_text_bytes(b"a\rb"), b"a\rb");
    }
}
