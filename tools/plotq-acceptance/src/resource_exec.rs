//! Controlled resource-probe execution.
//!
//! The only executable this module launches is the standalone probe named in
//! [`crate::resources::PROBE_MANIFEST`]. A standard selects the spec and evidence
//! paths; it can never supply a program, shell command or arbitrary argument.
//! Execution is opt-in at the CLI. Engineering checks, `plan`, `evaluate` and
//! ordinary test runs never reach this module.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::resources::{
    Envelope, PROBE_BINARY_NAME, PROBE_LOCK, PROBE_MANIFEST, PROBE_SPEC_PREFIX, ProbeResult,
    ProbeSpec, ResourceBudget,
};
use crate::{
    Result, Standard, Status, canonical_sha256, inventory_hash, sha256, source_identity,
    workspace_path,
};

/// Default upper bound for one probe process.
const DEFAULT_PROBE_TIMEOUT_SECONDS: u64 = 300;
/// Hard ceiling accepted from a standard.
const MAX_PROBE_TIMEOUT_SECONDS: u64 = 600;
/// Fixed build timeout; compilation is not an acceptance measurement.
const BUILD_TIMEOUT_SECONDS: u64 = 180;

/// Result of one explicitly authorized probe execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExecutionStatus {
    /// The probe exited zero, wrote a result and every pre/post identity matched.
    Executed,
    /// The build or probe exceeded its fixed timeout.
    TimedOut,
    /// The build or probe returned a nonzero exit code, or the result was malformed.
    Failed,
    /// The probe exited zero but no result file exists.
    MissingResult,
    /// Source, spec, lockfile or program changed during execution.
    Stale,
    /// The result or envelope identities disagree with each other or the harness.
    Tampered,
    /// The probe executable could not be built or found.
    Unsupported,
    /// Execution was not explicitly requested.
    NotAuthorized,
}

impl ExecutionStatus {
    /// Stable identifier used in `resource-execution.json`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Executed => "EXECUTED",
            Self::TimedOut => "TIMEOUT",
            Self::Failed => "FAILED",
            Self::MissingResult => "MISSING_RESULT",
            Self::Stale => "STALE",
            Self::Tampered => "TAMPERED",
            Self::Unsupported => "UNSUPPORTED",
            Self::NotAuthorized => "NOT_AUTHORIZED",
        }
    }

    /// Dedicated exit code for the `resources` entry point.
    ///
    /// `EXECUTED` returns 0 here; the caller still has to apply the resource
    /// gate verdict, which can be `REVIEW_REQUIRED`, `FAIL` or `NOT_RUN`.
    pub fn exit_code(self) -> i32 {
        match self {
            Self::Executed => 0,
            Self::Failed => 1,
            Self::TimedOut => 5,
            Self::MissingResult => 6,
            Self::Stale => 7,
            Self::Tampered => 8,
            Self::NotAuthorized => 3,
            Self::Unsupported => 4,
        }
    }

    /// Acceptance gate state for a non-`EXECUTED` outcome.
    ///
    /// `EXECUTED` returns `None` because the resource gate still decides whether
    /// the evidence is `PASS`, `REVIEW_REQUIRED`, `FAIL` or `NOT_RUN`.
    pub fn acceptance_status(self) -> Option<Status> {
        match self {
            Self::Executed => None,
            Self::TimedOut | Self::Failed | Self::Tampered => Some(Status::Fail),
            Self::MissingResult | Self::Stale | Self::NotAuthorized => Some(Status::NotRun),
            Self::Unsupported => Some(Status::Unsupported),
        }
    }
}

/// Local execution receipt. It proves content association only; it is not a
/// cryptographic attestation and does not make an old result current.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionReceipt {
    schema_version: u32,
    status: ExecutionStatus,
    exit_code: i32,
    standard_sha256: String,
    standard_after_sha256: Option<String>,
    source_before_sha256: String,
    source_after_sha256: Option<String>,
    spec_before_sha256: String,
    spec_after_sha256: Option<String>,
    lock_before_sha256: String,
    lock_after_sha256: Option<String>,
    program_path: String,
    program_before_sha256: String,
    program_after_sha256: Option<String>,
    command: Vec<String>,
    timeout_seconds: u64,
    timed_out: bool,
    probe_exit_code: Option<i32>,
    result_path: String,
    result_sha256: Option<String>,
    envelope_path: String,
    mismatches: Vec<String>,
    started_unix_seconds: u64,
    finished_unix_seconds: Option<u64>,
    note: String,
}

impl ExecutionReceipt {
    /// Final execution status.
    pub fn status(&self) -> ExecutionStatus {
        self.status
    }

    /// Dedicated execution exit code.
    pub fn exit_code(&self) -> i32 {
        self.exit_code
    }

    /// Hash of the produced result, when one was written.
    pub fn result_sha256(&self) -> Option<&str> {
        self.result_sha256.as_deref()
    }

    /// Pre/post identity mismatches observed during execution.
    pub fn mismatches(&self) -> &[String] {
        &self.mismatches
    }

    /// Human-readable limitation or failure note.
    pub fn note(&self) -> &str {
        &self.note
    }
}

/// Execute the fixed probe after the caller has explicitly authorized it.
///
/// The output directory must be fresh. This function builds the standalone
/// probe, records pre-execution identities, runs the probe with a bounded
/// timeout, writes an envelope binding the exact result bytes, and re-checks
/// every input. It never accepts a command, program or argument from the
/// standard beyond the declared spec/result/envelope paths.
pub fn execute(
    root: &Path,
    standard_path: &Path,
    standard: &Standard,
    output: &Path,
) -> Result<ExecutionReceipt> {
    let config = standard
        .resources
        .as_ref()
        .ok_or("standard does not configure a resource probe")?;
    if !config.spec.starts_with(PROBE_SPEC_PREFIX) {
        return Err(format!(
            "resource spec must live below {PROBE_SPEC_PREFIX}: {}",
            config.spec
        )
        .into());
    }
    let timeout_seconds = config
        .timeout_seconds
        .unwrap_or(DEFAULT_PROBE_TIMEOUT_SECONDS);
    if !(1..=MAX_PROBE_TIMEOUT_SECONDS).contains(&timeout_seconds) {
        return Err(format!(
            "resource probe timeout must be between 1 and {MAX_PROBE_TIMEOUT_SECONDS} seconds"
        )
        .into());
    }
    fs::create_dir_all(output.join("logs"))?;
    let spec_path = workspace_path(root, &config.spec)?;
    let spec_bytes = fs::read(&spec_path)?;
    let spec: ProbeSpec = serde_json::from_slice(&spec_bytes)
        .map_err(|error| format!("malformed resource spec: {error}"))?;
    crate::resources::validate_spec(&spec)?;
    let result_path = workspace_path(output, &config.result)?;
    let envelope_path = workspace_path(output, &config.envelope)?;
    for path in [&result_path, &envelope_path] {
        if path.exists() {
            return Err(format!("resource output already exists: {}", path.display()).into());
        }
    }
    if let Some(parent) = result_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Some(parent) = envelope_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let standard_sha256 = canonical_sha256(standard_path)?;
    let source_before = source_identity(root)?;
    let source_before_sha256 = inventory_hash(&source_before)?;
    write_json(&output.join("resource-source.before.json"), &source_before)?;
    let lock_path = workspace_path(root, PROBE_LOCK)?;
    let lock_before_sha256 = sha256(&lock_path)?;
    let spec_before_sha256 = sha256(&spec_path)?;
    let started_unix_seconds = now_unix()?;

    let build_args = vec![
        "build".to_string(),
        "--release".to_string(),
        "--locked".to_string(),
        "--manifest-path".to_string(),
        PROBE_MANIFEST.to_string(),
        "--bin".to_string(),
        PROBE_BINARY_NAME.to_string(),
        "--message-format=json".to_string(),
    ];
    let build = crate::runner::launch(
        root,
        output,
        "resource-probe-build",
        Path::new("cargo"),
        &build_args,
        Duration::from_secs(BUILD_TIMEOUT_SECONDS),
    )?;
    let pre = json!({
        "schema_version": 1,
        "status": "PRE_EXECUTION",
        "standard_sha256": standard_sha256,
        "source_sha256": source_before_sha256,
        "spec_sha256": spec_before_sha256,
        "lock_sha256": lock_before_sha256,
        "build": {
            "command": build_args,
            "exit_code": build.exit_code,
            "timed_out": build.timed_out,
            "stdout_path": build.stdout_path,
            "stderr_path": build.stderr_path
        },
        "note": "Recorded before the probe starts; this file is not an acceptance result."
    });
    write_json(&output.join("resource-execution.pre.json"), &pre)?;
    if build.timed_out || build.exit_code != Some(0) {
        let status = if build.timed_out {
            ExecutionStatus::TimedOut
        } else {
            ExecutionStatus::Failed
        };
        let receipt = finish_receipt(FinishInput {
            status,
            standard_sha256,
            source_before_sha256,
            source_after_sha256: None,
            spec_before_sha256,
            spec_after_sha256: None,
            lock_before_sha256,
            lock_after_sha256: None,
            program_path: String::new(),
            program_before_sha256: String::new(),
            program_after_sha256: None,
            command: build_args,
            timeout_seconds,
            timed_out: build.timed_out,
            probe_exit_code: build.exit_code,
            result_path,
            result_sha256: None,
            envelope_path,
            mismatches: vec!["probe build failed or timed out".into()],
            started_unix_seconds,
            note: "The probe binary was not executed. Inspect the build logs.".into(),
        });
        write_json(&output.join("resource-execution.json"), &receipt)?;
        return Ok(receipt);
    }
    let program_path = match find_executable(&output.join(&build.stdout_path)) {
        Ok(path) => path,
        Err(error) => {
            let receipt = finish_receipt(FinishInput {
                status: ExecutionStatus::Unsupported,
                standard_sha256,
                source_before_sha256,
                source_after_sha256: None,
                spec_before_sha256,
                spec_after_sha256: None,
                lock_before_sha256,
                lock_after_sha256: None,
                program_path: String::new(),
                program_before_sha256: String::new(),
                program_after_sha256: None,
                command: build_args,
                timeout_seconds,
                timed_out: false,
                probe_exit_code: None,
                result_path,
                result_sha256: None,
                envelope_path,
                mismatches: vec![error.to_string()],
                started_unix_seconds,
                note: "Cargo did not report the probe executable; no probe was run.".into(),
            });
            write_json(&output.join("resource-execution.json"), &receipt)?;
            return Ok(receipt);
        }
    };
    let program_before_sha256 = sha256(&program_path)?;
    let command = vec![
        program_path.to_string_lossy().into_owned(),
        "probe".to_string(),
        spec_path.to_string_lossy().into_owned(),
        result_path.to_string_lossy().into_owned(),
        standard_sha256.clone(),
        source_before_sha256.clone(),
        lock_before_sha256.clone(),
    ];
    // Persist the executable identity and argv before launching it. A crash or
    // timeout must not leave only a post-hoc claim about what was executed.
    write_json(
        &output.join("resource-probe.pre.json"),
        &json!({
            "standard_sha256": standard_sha256,
            "source_sha256": source_before_sha256,
            "spec_sha256": spec_before_sha256,
            "lock_sha256": lock_before_sha256,
            "program_sha256": program_before_sha256,
            "command": command,
            "timeout_seconds": timeout_seconds,
        }),
    )?;
    let probe = crate::runner::launch(
        root,
        output,
        "resource-probe",
        &program_path,
        &command[1..],
        Duration::from_secs(timeout_seconds),
    )?;

    let result_bytes = fs::read(&result_path).ok();
    let result_sha256 = result_bytes
        .as_ref()
        .map(|bytes| format!("{:x}", Sha256::digest(bytes)));
    let mut mismatches = Vec::new();
    let source_after_sha256 = inventory_hash(&source_identity(root)?).ok();
    let spec_after_sha256 = sha256(&spec_path).ok();
    let lock_after_sha256 = sha256(&lock_path).ok();
    let program_after_sha256 = sha256(&program_path).ok();
    let standard_after_sha256 = canonical_sha256(standard_path).ok();
    if standard_after_sha256.as_deref() != Some(standard_sha256.as_str()) {
        mismatches.push("acceptance standard changed during execution".into());
    }
    if source_after_sha256.as_deref() != Some(source_before_sha256.as_str()) {
        mismatches.push("source inventory changed during probe execution".into());
    }
    if spec_after_sha256.as_deref() != Some(spec_before_sha256.as_str()) {
        mismatches.push("probe spec changed during execution".into());
    }
    if lock_after_sha256.as_deref() != Some(lock_before_sha256.as_str()) {
        mismatches.push("lockfile changed during probe execution".into());
    }
    if program_after_sha256.as_deref() != Some(program_before_sha256.as_str()) {
        mismatches.push("probe executable changed during execution".into());
    }

    let mut status = if probe.timed_out {
        ExecutionStatus::TimedOut
    } else if probe.exit_code != Some(0) {
        ExecutionStatus::Failed
    } else if result_bytes.is_none() {
        ExecutionStatus::MissingResult
    } else {
        ExecutionStatus::Executed
    };
    let mut note = "Execution reached a terminal state.".to_string();
    if status == ExecutionStatus::Executed {
        match bind_envelope(
            result_bytes.as_deref(),
            &envelope_path,
            &standard_sha256,
            &source_before_sha256,
            &lock_before_sha256,
            &program_before_sha256,
            &spec_before_sha256,
        ) {
            Ok(()) => {}
            Err(BindError::Malformed(error)) => {
                status = ExecutionStatus::Failed;
                note = format!("Probe result is malformed or lacks provenance: {error}");
            }
            Err(BindError::Tampered(error)) => {
                status = ExecutionStatus::Tampered;
                note = error;
            }
        }
    }
    if !mismatches.is_empty() && status == ExecutionStatus::Executed {
        status = ExecutionStatus::Stale;
        note = "Inputs changed while the probe was running; the result is kept but is not current evidence.".into();
    }
    let mut receipt = finish_receipt(FinishInput {
        status,
        standard_sha256,
        source_before_sha256,
        source_after_sha256,
        spec_before_sha256,
        spec_after_sha256,
        lock_before_sha256,
        lock_after_sha256,
        program_path: program_path.to_string_lossy().into_owned(),
        program_before_sha256,
        program_after_sha256,
        command,
        timeout_seconds,
        timed_out: probe.timed_out,
        probe_exit_code: probe.exit_code,
        result_path,
        result_sha256,
        envelope_path,
        mismatches,
        started_unix_seconds,
        note,
    });
    receipt.standard_after_sha256 = standard_after_sha256;
    write_json(&output.join("resource-execution.json"), &receipt)?;
    Ok(receipt)
}

/// Re-evaluate resource evidence without executing anything.
pub fn resource_verdict(
    root: &Path,
    standard_path: &Path,
    standard: &Standard,
    evidence: &Path,
) -> Result<(Status, Vec<String>)> {
    let config = standard
        .resources
        .as_ref()
        .ok_or("standard does not configure a resource probe")?;
    let spec_path = workspace_path(root, &config.spec)?;
    let spec_bytes = fs::read(&spec_path)?;
    let spec: ProbeSpec = serde_json::from_slice(&spec_bytes)
        .map_err(|error| format!("malformed resource spec: {error}"))?;
    let spec_sha256 = format!("{:x}", Sha256::digest(&spec_bytes));
    let result_path = workspace_path(evidence, &config.result)?;
    let envelope_path = workspace_path(evidence, &config.envelope)?;
    let result: Option<ProbeResult> = read_optional(&result_path)?;
    let envelope: Option<Envelope> = read_optional(&envelope_path)?;
    let result_sha256 = match fs::read(&result_path) {
        Ok(bytes) => Some(format!("{:x}", Sha256::digest(&bytes))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("cannot read resource result: {error}").into()),
    };
    let standard_sha256 = canonical_sha256(standard_path)?;
    let source_sha256 = inventory_hash(&source_identity(root)?)?;
    let lock_path = workspace_path(root, PROBE_LOCK)?;
    let lock_sha256 = sha256(&lock_path)?;
    let (verdict, mut details) = crate::resources::assess(
        &config.probe,
        config.budget,
        envelope.as_ref(),
        &spec,
        &spec_sha256,
        result_sha256.as_deref().unwrap_or(""),
        result.as_ref(),
        &standard_sha256,
        &source_sha256,
        &lock_sha256,
    );
    details.insert(0, format!("Resource probe verdict {}", verdict.id()));
    let status = match verdict {
        crate::resources::Verdict::Pass => Status::Pass,
        crate::resources::Verdict::Fail => Status::Fail,
        crate::resources::Verdict::ReviewRequired => Status::ReviewRequired,
        crate::resources::Verdict::NotRun => Status::NotRun,
    };
    Ok((status, details))
}

/// Write `resources.json` and `summary.md` for one resource-only evaluation.
///
/// `exit_code` is passed separately because `FAIL` from a probe timeout or a
/// tampered envelope keeps its dedicated execution exit code.
pub fn write_resource_report(
    output: &Path,
    status: Status,
    exit_code: i32,
    details: &[String],
) -> Result<()> {
    let document = json!({
        "schema_version": 1,
        "status": status,
        "exit_code": exit_code,
        "details": details,
        "note": "Local content-linked receipts are not cryptographic execution attestations."
    });
    write_json(&output.join("resources.json"), &document)?;
    let mut summary = format!("# PlotQ resource acceptance\n\nStatus: {status:?} ({exit_code})\n\n");
    for detail in details {
        summary.push_str(&format!("- {}\n", detail.replace(['\r', '\n'], " ")));
    }
    fs::write(output.join("summary.md"), summary)?;
    Ok(())
}

/// Budget declared by the standard, or `None` when it is not configured.
pub fn configured_budget(standard: &Standard) -> Option<ResourceBudget> {
    standard.resources.as_ref().map(|config| config.budget)
}

enum BindError {
    Malformed(String),
    Tampered(String),
}

fn bind_envelope(
    result_bytes: Option<&[u8]>,
    envelope_path: &Path,
    standard_sha256: &str,
    source_sha256: &str,
    lock_sha256: &str,
    program_sha256: &str,
    spec_sha256: &str,
) -> std::result::Result<(), BindError> {
    let Some(bytes) = result_bytes else {
        return Err(BindError::Malformed("result file missing".into()));
    };
    let result: ProbeResult =
        serde_json::from_slice(bytes).map_err(|error| BindError::Malformed(error.to_string()))?;
    let Some(provenance) = result.provenance.as_ref() else {
        return Err(BindError::Malformed(
            "result has no production-time provenance".into(),
        ));
    };
    if provenance.standard_sha256 != standard_sha256
        || provenance.source_sha256 != source_sha256
        || provenance.lock_sha256 != lock_sha256
        || provenance.program_sha256 != program_sha256
    {
        return Err(BindError::Tampered(
            "Probe result provenance does not match the identities recorded before execution"
                .into(),
        ));
    }
    if provenance.spec_sha256 != result.spec_sha256 || provenance.spec_sha256 != spec_sha256 {
        return Err(BindError::Tampered(
            "Probe result provenance names a different spec than the result body".into(),
        ));
    }
    let envelope = json!({
        "schema_version": result.schema_version,
        "standard_sha256": provenance.standard_sha256,
        "source_sha256": provenance.source_sha256,
        "spec_sha256": provenance.spec_sha256,
        "result_sha256": format!("{:x}", Sha256::digest(bytes)),
        "program_sha256": provenance.program_sha256,
        "lock_sha256": provenance.lock_sha256,
        "produced_unix_seconds": provenance.produced_unix_seconds,
    });
    if envelope_path.exists() {
        return Err(BindError::Tampered(format!(
            "resource envelope already exists: {}",
            envelope_path.display()
        )));
    }
    write_json(envelope_path, &envelope)
        .map_err(|error| BindError::Malformed(error.to_string()))?;
    if result.spec_sha256.len() != 64 {
        return Err(BindError::Tampered(
            "Probe result spec hash is not a SHA-256 value".into(),
        ));
    }
    Ok(())
}

struct FinishInput {
    status: ExecutionStatus,
    standard_sha256: String,
    source_before_sha256: String,
    source_after_sha256: Option<String>,
    spec_before_sha256: String,
    spec_after_sha256: Option<String>,
    lock_before_sha256: String,
    lock_after_sha256: Option<String>,
    program_path: String,
    program_before_sha256: String,
    program_after_sha256: Option<String>,
    command: Vec<String>,
    timeout_seconds: u64,
    timed_out: bool,
    probe_exit_code: Option<i32>,
    result_path: PathBuf,
    result_sha256: Option<String>,
    envelope_path: PathBuf,
    mismatches: Vec<String>,
    started_unix_seconds: u64,
    note: String,
}

fn finish_receipt(input: FinishInput) -> ExecutionReceipt {
    ExecutionReceipt {
        schema_version: 1,
        status: input.status,
        exit_code: input.status.exit_code(),
        standard_sha256: input.standard_sha256,
        standard_after_sha256: None,
        source_before_sha256: input.source_before_sha256,
        source_after_sha256: input.source_after_sha256,
        spec_before_sha256: input.spec_before_sha256,
        spec_after_sha256: input.spec_after_sha256,
        lock_before_sha256: input.lock_before_sha256,
        lock_after_sha256: input.lock_after_sha256,
        program_path: input.program_path,
        program_before_sha256: input.program_before_sha256,
        program_after_sha256: input.program_after_sha256,
        command: input.command,
        timeout_seconds: input.timeout_seconds,
        timed_out: input.timed_out,
        probe_exit_code: input.probe_exit_code,
        result_path: input.result_path.to_string_lossy().into_owned(),
        result_sha256: input.result_sha256,
        envelope_path: input.envelope_path.to_string_lossy().into_owned(),
        mismatches: input.mismatches,
        started_unix_seconds: input.started_unix_seconds,
        finished_unix_seconds: now_unix().ok(),
        note: input.note,
    }
}

fn find_executable(log: &Path) -> Result<PathBuf> {
    let text = fs::read_to_string(log)?;
    let mut executable = None;
    for line in text.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value["reason"].as_str() != Some("compiler-artifact")
            || value["target"]["name"].as_str() != Some(PROBE_BINARY_NAME)
        {
            continue;
        }
        if let Some(path) = value["executable"].as_str() {
            executable = Some(PathBuf::from(path));
        }
    }
    executable.ok_or_else(|| "cargo build did not report the probe executable".into())
}

fn read_optional<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    fs::write(path, bytes)?;
    Ok(())
}

fn now_unix() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}
