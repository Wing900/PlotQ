//! Fixed GPU line producers and content-bound evidence adapters.

mod benchmark;
mod image;

pub(crate) use benchmark::verify as verify_performance;
pub(crate) use image::inspect as inspect_images;

use crate::evidence::{CommandReceipt, Receipt};
use crate::{ExecutionFlags, Result, Standard, inventory_hash, sha256, source_identity};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};

const EXPERIMENT: &str = "experiments/2026-11-11-gpu-line";

pub(crate) fn supports_profile(id: &str) -> bool {
    matches!(
        id,
        "gpu-line-v1"
            | "gpu-line-v2"
            | "gpu-line-round-v1"
            | "gpu-line-round-v2"
            | "gpu-line-square-v1"
            | "gpu-line-dash-v1"
            | "gpu-line-curve-v1"
            | "gpu-line-close-v1"
    )
}

pub(super) fn read(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub(super) fn write(path: &Path, value: &Value) -> Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

pub(super) fn persist(output: &Path, receipt: &Receipt) -> Result<()> {
    fs::write(
        output.join("gx-run-receipt.json"),
        serde_json::to_vec_pretty(receipt)?,
    )?;
    Ok(())
}

pub(super) fn execute(
    root: &Path,
    output: &Path,
    receipt: &mut Receipt,
    id: &str,
    program: &Path,
    args: Vec<String>,
) -> Result<bool> {
    let command =
        crate::runner::launch(root, output, id, program, &args, Duration::from_secs(300))?;
    let ok = crate::runner::successful(&command);
    receipt.commands.push(command);
    persist(output, receipt)?;
    Ok(ok)
}

pub(super) fn binary(root: &Path, name: &str) -> std::path::PathBuf {
    root.join("output/build/cargo/release")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

pub(super) fn python(root: &Path) -> std::path::PathBuf {
    root.join(if cfg!(windows) {
        ".venv-baseline/Scripts/python.exe"
    } else {
        ".venv-baseline/bin/python"
    })
}

pub(super) fn checked_command(
    command: &CommandReceipt,
    program: &Path,
    args: &[String],
    evidence: &Path,
) -> Result<()> {
    if command.program != program.to_string_lossy()
        || command.args != args
        || !crate::runner::successful(command)
    {
        return Err(format!("missing, unexpected or failed execution: {}", command.id).into());
    }
    for (relative, hash) in [
        (&command.stdout_path, &command.stdout_sha256),
        (&command.stderr_path, &command.stderr_sha256),
    ] {
        if sha256(&crate::workspace_path(evidence, relative)?)? != *hash {
            return Err("execution log hash mismatch".into());
        }
    }
    Ok(())
}

pub(super) fn receipt(root: &Path, evidence: &Path, standard: &Standard) -> Result<Receipt> {
    let receipt: Receipt =
        serde_json::from_slice(&fs::read(evidence.join("gx-run-receipt.json"))?)?;
    let profile = read(&evidence.join("gpu-line-standard.json"))?;
    if !supports_profile(&standard.id)
        || !receipt.complete
        || receipt.schema_version != 1
        || receipt.source_sha256 != inventory_hash(&source_identity(root)?)?
        || profile["standard_sha256"] != receipt.standard_sha256
        || profile["standard"] != serde_json::to_value(standard)?
    {
        return Err(
            "GPU line receipt is incomplete or belongs to a different source/profile".into(),
        );
    }
    Ok(receipt)
}

pub(crate) fn collect(
    root: &Path,
    standard: &Standard,
    output: &Path,
    flags: ExecutionFlags,
    receipt: &mut Receipt,
) -> Result<()> {
    validate_inputs(root, standard)?;
    write(
        &output.join("gpu-line-standard.json"),
        &serde_json::json!({
            "standard_sha256":receipt.standard_sha256,"standard":standard
        }),
    )?;
    if flags.images && !image::collect(root, standard, output, receipt)? {
        return Ok(());
    }
    if flags.benchmarks {
        benchmark::collect(root, standard, output, receipt)?;
    }
    Ok(())
}

/// Read-only input/profile integrity check; launches no worker, GPU or test.
pub fn validate_inputs(root: &Path, standard: &Standard) -> Result<()> {
    standard.validate()?;
    if !supports_profile(&standard.id) {
        return Err("expected a supported GPU line profile".into());
    }
    image::validate_fixtures(root, standard)?;
    benchmark::validate_inputs(root, standard)?;
    Ok(())
}
