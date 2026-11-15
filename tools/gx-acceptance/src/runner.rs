use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::evidence::{CommandReceipt, Receipt};
use crate::{
    AcceptanceReport, Result, Standard, canonical_sha256, evaluate, inventory_hash, sha256,
    source_identity,
};

/// Execution permissions passed explicitly on this invocation's command line.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExecutionFlags {
    /// Permit fixed formal semantic regression commands.
    pub tests: bool,
    /// Permit GPU images, official references and image comparison.
    pub images: bool,
    /// Permit serial paired performance collection.
    pub benchmarks: bool,
}

fn fixed(id: &str) -> Option<Vec<&'static str>> {
    Some(match id {
        "format" => vec!["fmt", "--all", "--", "--check"],
        "build-core-default" => vec!["build", "-p", "matplotlib-gx-core", "--lib", "--locked"],
        "lint-core-default" => vec![
            "clippy",
            "-p",
            "matplotlib-gx-core",
            "--lib",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        "build-core" => vec![
            "build",
            "-p",
            "matplotlib-gx-core",
            "--lib",
            "--features",
            "gpu",
            "--locked",
        ],
        "lint-core" => vec![
            "clippy",
            "-p",
            "matplotlib-gx-core",
            "--lib",
            "--features",
            "gpu",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        "lint-acceptance" => vec![
            "clippy",
            "-p",
            "gx-acceptance",
            "--lib",
            "--bin",
            "gx-acceptance",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
        "semantic-tests" => vec![
            "test",
            "-p",
            "matplotlib-gx-core",
            "--features",
            "gpu",
            "--lib",
            "--test",
            "line2d_contract",
            "--test",
            "axis_ticks_contract",
            "--test",
            "gpu_line_contract",
            "--test",
            "gpu_curve_contract",
            "--locked",
            "--",
            "--nocapture",
        ],
        "acceptance-tests" => vec!["test", "-p", "gx-acceptance", "--locked"],
        _ => return None,
    })
}

pub(crate) fn expected_command(command: &CommandReceipt) -> bool {
    command.program == "cargo"
        && fixed(&command.id).is_some_and(|args| {
            args.iter().map(|s| s.to_string()).collect::<Vec<_>>() == command.args
        })
}

pub(crate) fn launch(
    root: &Path,
    output: &Path,
    id: &str,
    program: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<CommandReceipt> {
    let stdout_path = format!("logs/{id}.stdout.log");
    let stderr_path = format!("logs/{id}.stderr.log");
    let stdout = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join(&stdout_path))?;
    let stderr = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join(&stderr_path))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    command.env("MPLCONFIGDIR", output.join("mplconfig"));
    for (key, value) in fixed_env(id) {
        command.env(key, value);
    }
    let mut child = command.spawn()?;
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > timeout {
            timed_out = true;
            #[cfg(windows)]
            {
                let _ = Command::new("taskkill")
                    .args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = child.kill();
            break child.wait()?;
        }
        thread::sleep(Duration::from_millis(50));
    };
    Ok(CommandReceipt {
        id: id.into(),
        program: program.to_string_lossy().into(),
        args: args.to_vec(),
        exit_code: status.code(),
        timed_out,
        stdout_sha256: sha256(&output.join(&stdout_path))?,
        stderr_sha256: sha256(&output.join(&stderr_path))?,
        stdout_path,
        stderr_path,
    })
}

pub(crate) fn cargo(root: &Path, output: &Path, id: &str) -> Result<CommandReceipt> {
    let args = fixed(id)
        .ok_or("unknown fixed command id")?
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    launch(
        root,
        output,
        id,
        Path::new("cargo"),
        &args,
        Duration::from_secs(180),
    )
}

/// Device tests stay out of a plain developer `cargo test`; the acceptance run
/// opts in so the recorded log proves the GPU contracts executed.
fn fixed_env(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        id if id == "semantic-tests" || id.starts_with("c04-tests-") => &[("GX_GPU_TESTS", "1")],
        _ => &[],
    }
}

pub(crate) fn successful(receipt: &CommandReceipt) -> bool {
    receipt.exit_code == Some(0) && !receipt.timed_out
}

/// Execute only fixed, explicitly permitted steps, then evaluate actual evidence.
///
/// Caller creates a fresh output directory. No standard JSON contains executable
/// commands. Default invocation never starts tests, images or benchmarks.
///
/// The old CPU/lyon image and benchmark producers were removed on 2026-11-11.
/// GPU line images and paired benchmarks use the gpu-line-v1/v2 fixed
/// producers. Other profiles cannot execute image or benchmark commands.
pub fn run(
    root: &Path,
    standard_path: &Path,
    standard: &Standard,
    output: &Path,
    flags: ExecutionFlags,
) -> Result<AcceptanceReport> {
    standard.validate()?;
    if flags.images && !crate::is_gpu_line_profile(&standard.id) {
        return Err("GPU line image execution is not wired into the fixed runner: the retired CPU mesh image targets were removed and the new GPU line experiment requires a new profile/runner. No PASS is produced.".into());
    }
    if flags.benchmarks && !crate::is_gpu_line_profile(&standard.id) {
        return Err("GPU line benchmark execution is not wired into the fixed runner: the retired stroke benchmark target was removed and no GPU line benchmark profile exists. No PASS is produced.".into());
    }
    fs::create_dir(output.join("logs"))?;
    let source = source_identity(root)?;
    let mut receipt = Receipt {
        schema_version: 1,
        complete: false,
        standard_sha256: canonical_sha256(standard_path)?,
        source_sha256: inventory_hash(&source)?,
        commands: Vec::new(),
        execute_tests: flags.tests,
        execute_images: flags.images,
        execute_benchmarks: flags.benchmarks,
        image_directory: flags.images.then(|| "images".into()),
    };
    let mut engineering_ok = true;
    fs::write(
        output.join("gx-run-receipt.json"),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    for id in [
        "format",
        "build-core-default",
        "lint-core-default",
        "build-core",
        "lint-core",
        "lint-acceptance",
    ] {
        let result = cargo(root, output, id)?;
        engineering_ok &= successful(&result);
        receipt.commands.push(result);
        fs::write(
            output.join("gx-run-receipt.json"),
            serde_json::to_vec_pretty(&receipt)?,
        )?;
        if !engineering_ok {
            break;
        }
    }
    if flags.tests && engineering_ok {
        receipt
            .commands
            .push(cargo(root, output, "semantic-tests")?);
        receipt
            .commands
            .push(cargo(root, output, "acceptance-tests")?);
    }
    let semantics_ok = receipt.commands.iter().all(successful);
    if engineering_ok && semantics_ok && (flags.images || flags.benchmarks) {
        crate::gpu_line::collect(root, standard, output, flags, &mut receipt)?;
    }
    receipt.complete = true;
    fs::write(
        output.join("gx-run-receipt.json"),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    let mut report = evaluate(root, standard_path, standard, output)?;
    if receipt.source_sha256 != inventory_hash(&source_identity(root)?)? {
        report.limitations.push(
            "Source changed during execution; current receipts cannot validate the new tree".into(),
        );
    }
    Ok(report)
}
