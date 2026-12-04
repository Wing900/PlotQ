//! The fixed execution list: every experiment, failures isolated.
//!
//! One experiment failing must not stop the rest. Each stage returns a
//! [`StageResult`]; the suite records it, keeps going, and reports at the end.
//! A `FAIL` here means "ran and the answer was no", never "did not run".

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config;
use crate::records::{Recorder, sha256_file};

/// Status of one stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Pass,
    Fail,
    /// Executed, but the result is a capability gap rather than a measurement.
    Unsupported,
    /// Never executed. Never rewritten as `Pass`.
    NotRun,
    /// An outside condition stopped it (no device, for instance).
    Blocked,
}

impl Status {
    /// Lowercase name for records and the report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Unsupported => "UNSUPPORTED",
            Self::NotRun => "NOT_RUN",
            Self::Blocked => "BLOCKED",
        }
    }
}

/// What one stage produced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StageResult {
    /// Stage id, e.g. `A1` or `lifecycle-3`.
    pub stage: String,
    pub status: Status,
    /// One-line finding, derived from the recorded data.
    pub summary: String,
    /// Paths of the evidence this stage wrote.
    pub evidence: Vec<String>,
    /// Set when the stage failed: the actual error, not a paraphrase.
    pub error: Option<String>,
}

impl StageResult {
    /// A passing stage.
    pub fn pass(stage: &str, summary: impl Into<String>, evidence: Vec<String>) -> Self {
        Self {
            stage: stage.to_string(),
            status: Status::Pass,
            summary: summary.into(),
            evidence,
            error: None,
        }
    }

    /// A failing stage, with the error that caused it.
    pub fn fail(stage: &str, summary: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            stage: stage.to_string(),
            status: Status::Fail,
            summary: summary.into(),
            evidence: Vec::new(),
            error: Some(error.into()),
        }
    }

    /// A stage that ran but found the capability missing.
    pub fn unsupported(stage: &str, summary: impl Into<String>, evidence: Vec<String>) -> Self {
        Self {
            stage: stage.to_string(),
            status: Status::Unsupported,
            summary: summary.into(),
            evidence,
            error: None,
        }
    }

    /// A stage stopped by an outside condition.
    pub fn blocked(stage: &str, summary: impl Into<String>, error: impl Into<String>) -> Self {
        Self {
            stage: stage.to_string(),
            status: Status::Blocked,
            summary: summary.into(),
            evidence: Vec::new(),
            error: Some(error.into()),
        }
    }
}

/// The whole run's outcome.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuiteReport {
    pub run_id: String,
    pub source_fingerprint: String,
    pub stages: Vec<StageResult>,
    /// Path of every file the run wrote or produced.
    pub evidence_root: String,
}

impl SuiteReport {
    /// Exit code: non-zero when any stage failed, blocked or did not run.
    ///
    /// `Unsupported` is a capability statement, not a failure of the run, so it
    /// does not by itself make the run non-zero.
    pub fn exit_code(&self) -> i32 {
        if self
            .stages
            .iter()
            .any(|stage| matches!(stage.status, Status::Fail | Status::Blocked | Status::NotRun))
        {
            1
        } else {
            0
        }
    }

    /// Human-readable stage table, printed at the end.
    pub fn table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "run {} | fingerprint {}\n",
            self.run_id, self.source_fingerprint
        ));
        out.push_str(&format!(
            "{:<16} {:<12} {}\n",
            "stage", "status", "summary"
        ));
        for stage in &self.stages {
            out.push_str(&format!(
                "{:<16} {:<12} {}\n",
                stage.stage,
                stage.status.name(),
                stage.summary
            ));
            if let Some(error) = &stage.error {
                out.push_str(&format!("{:18}error: {error}\n", ""));
            }
        }
        out
    }
}

impl std::fmt::Display for SuiteReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.table())
    }
}

/// Fingerprint of the protected product sources.
///
/// Covers the whole `src-core/plotq-core/src/` tree including files git does not
/// track, plus the root manifests and the product benchmark. A commit id cannot
/// stand in for this: the working tree carries uncommitted product code.
pub fn source_fingerprint(repo_root: &Path) -> std::io::Result<String> {
    let mut lines = Vec::new();
    let engine_src = repo_root.join("src-core/plotq-core/src");
    let mut files = Vec::new();
    collect_files(&engine_src, &mut files)?;
    files.sort();
    for path in &files {
        let relative = path
            .strip_prefix(repo_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        lines.push(format!("{}  {}", sha256_file(path)?, relative));
    }
    for extra in [
        "Cargo.toml",
        "Cargo.lock",
        "src-core/plotq-core/Cargo.toml",
        "tests/unit/gx_product_benchmark.rs",
    ] {
        let path = repo_root.join(extra);
        lines.push(format!("{}  {}", sha256_file(&path)?, extra));
    }
    Ok(crate::records::sha256_bytes(lines.join("\n").as_bytes()))
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

/// Per-file fingerprint list, saved beside the hash so the comparison is
/// per-path rather than all-or-nothing.
pub fn fingerprint_manifest(repo_root: &Path) -> std::io::Result<serde_json::Value> {
    let mut entries = serde_json::Map::new();
    let mut files = Vec::new();
    collect_files(&repo_root.join("src-core/plotq-core/src"), &mut files)?;
    files.sort();
    for path in &files {
        let relative = path
            .strip_prefix(repo_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        entries.insert(
            relative,
            serde_json::Value::String(sha256_file(path)?),
        );
    }
    for extra in [
        "Cargo.toml",
        "Cargo.lock",
        "src-core/plotq-core/Cargo.toml",
        "tests/unit/gx_product_benchmark.rs",
    ] {
        entries.insert(
            extra.to_string(),
            serde_json::Value::String(sha256_file(&repo_root.join(extra))?),
        );
    }
    let fonts = crate::fixtures::fixture_dir();
    for font in ["DejaVuSans.ttf", "SimHei.ttf", "manifest.json"] {
        entries.insert(
            format!("tests/fixtures/gx-t1-text/{font}"),
            serde_json::Value::String(sha256_file(&fonts.join(font))?),
        );
    }
    Ok(serde_json::Value::Object(entries))
}

/// Run one suite selection.
pub fn run(suite: &str, out: &Path) -> Result<SuiteReport, String> {
    let repo_root = repo_root()?;
    std::fs::create_dir_all(out).map_err(|error| format!("create {}: {error}", out.display()))?;
    let run_id = out
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "run".to_string());

    let fingerprint = source_fingerprint(&repo_root)
        .map_err(|error| format!("source fingerprint: {error}"))?;
    // Protected-before is written before any experiment touches the device.
    write_json(
        &out.join("protected-before.json"),
        &fingerprint_manifest(&repo_root).map_err(|error| format!("fingerprint: {error}"))?,
    )?;

    let mut recorder = Recorder::open(out.join("execution.jsonl"))
        .map_err(|error| format!("execution recorder: {error}"))?;
    let mut stages = Vec::new();

    let want = |name: &str| suite == "all" || suite == name;

    // Every stage runs inside `catch_unwind`: a wgpu validation error panics on
    // the calling thread, and one broken pipeline must not end the run. The panic
    // message becomes the stage's recorded error.
    if want("oracle") {
        stages.push(guard("A1-A5", || {
            crate::oracle::run_suite(&run_id, &fingerprint, out, &repo_root)
        }));
    }
    if want("diagnose") {
        stages.push(guard("L8", || crate::diagnose::run(out)));
    }
    if suite == "retained-motion" {
        stages.push(guard("retained-B3", || crate::image::run_retained_motion(out)));
    }
    if suite == "retained-reference" {
        stages.push(guard("reference-stability", || crate::image::reference_stability(out)));
    }
    if want("indirect") {
        stages.push(guard("B1-B5", || {
            crate::indirect_suite::run_suite(out)
        }));
    }
    if want("capacity") {
        stages.push(guard("C1-C5", || {
            crate::capacity::run_suite(out)
        }));
    }
    if want("updates") {
        stages.push(guard("D1-D5", || {
            crate::updates::run_suite(out)
        }));
    }
    if want("lifecycle") {
        stages.push(guard("lifecycle", || {
            crate::lifecycle::run_suite(&run_id, &fingerprint, out)
        }));
    }
    if std::env::var_os("GX_CLEAR_PROBE").is_some() {
        stages.push(guard("clear-probe", || {
            match crate::restore::probe_clear(&out.join("images")) {
                Ok(pixel) => crate::suite::StageResult::pass(
                    "clear-probe",
                    format!("first pixel after clear: {pixel:?}"),
                    Vec::new(),
                ),
                Err(error) => crate::suite::StageResult::fail("clear-probe", "probe failed", error),
            }
        }));
    }
    if want("restore") || suite == "all" {
        stages.push(guard("L7", || crate::restore::run_suite(out)));
    }
    if want("stream") || suite == "all" {
        stages.push(guard("B3-stream", || crate::stream::run_suite(out)));
    }
    if want("clip") || suite == "all" {
        stages.push(guard("A6", || crate::clip_bounds::run_suite(out)));
    }
    if want("product") {
        stages.push(guard("product-baseline", || {
            crate::baseline::run_suite(&run_id, &fingerprint, out, &repo_root)
        }));
    }

    for stage in &stages {
        recorder
            .write(stage)
            .map_err(|error| format!("execution record: {error}"))?;
    }
    recorder.flush().map_err(|error| format!("flush: {error}"))?;

    write_json(
        &out.join("protected-after.json"),
        &fingerprint_manifest(&repo_root).map_err(|error| format!("fingerprint after: {error}"))?,
    )?;

    let report = SuiteReport {
        run_id,
        source_fingerprint: fingerprint,
        stages,
        evidence_root: out.display().to_string(),
    };
    Ok(report)
}

/// Repository root: two levels above this crate.
pub fn repo_root() -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .ancestors()
        .nth(2)
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate the repository root".to_string())
}

/// Write pretty JSON, failing loudly.
pub fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|error| format!("serialise: {error}"))?;
    std::fs::write(path, text).map_err(|error| format!("write {}: {error}", path.display()))
}

/// The scenes the suite runs, from `config::SCENES`.
pub fn suite_scenes() -> Vec<crate::fixtures::Scene> {
    config::SCENES
        .iter()
        .filter_map(|name| crate::fixtures::Scene::from_name(name))
        .collect()
}

/// Stage A, defined in `oracle.rs`.
pub fn oracle_suite(
    run_id: &str,
    fingerprint: &str,
    out: &Path,
    repo_root: &Path,
) -> StageResult {
    crate::oracle::run_suite(run_id, fingerprint, out, repo_root)
}

/// The product baseline run, read from the existing product benchmark's records.
pub fn product_suite(
    run_id: &str,
    fingerprint: &str,
    out: &Path,
    repo_root: &Path,
) -> StageResult {
    crate::baseline::run_suite(run_id, fingerprint, out, repo_root)
}

/// Run one stage, turning a panic into a recorded failure.
///
/// The alternative — letting a panic abort the process — would report the whole
/// run as incomplete when one candidate is broken, which the task forbids.
pub fn guard(stage: &str, body: impl FnOnce() -> StageResult) -> StageResult {
    let previous = std::panic::take_hook();
    // Silence the default hook so a caught panic does not print a backtrace that
    // looks like the run died; the message is recorded instead.
    std::panic::set_hook(Box::new(|_| {}));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
    std::panic::set_hook(previous);
    match outcome {
        Ok(result) => result,
        Err(payload) => {
            let message = if let Some(text) = payload.downcast_ref::<&str>() {
                (*text).to_string()
            } else if let Some(text) = payload.downcast_ref::<String>() {
                text.clone()
            } else {
                "panic with a non-string payload".to_string()
            };
            StageResult::fail(stage, format!("panic: {message}"), message)
        }
    }
}
