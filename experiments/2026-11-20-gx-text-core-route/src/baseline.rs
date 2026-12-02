//! The product baseline: run the existing benchmark, keep its raw records.
//!
//! The product benchmark is a `cargo test` target, so this stage runs it as a
//! child process — one command per scene, exactly as the task's PowerShell
//! protocol does — and keeps stdout, stderr, the exit code and the JSONL it
//! wrote. Nothing here reimplements a product scene: the product generates them.
//!
//! # Why a child process
//!
//! The product's scene generator is inside a test target of another crate. A copy
//! of it here would be a second implementation, and the two would drift. Running
//! the real target is also what makes the numbers comparable to the historical
//! batch1/batch2 runs.

use std::path::Path;
use std::process::Command;

use crate::suite::{StageResult, Status};

/// One scene's child-process outcome.
#[derive(Debug, Clone)]
pub struct BaselineRun {
    pub scene: String,
    pub exit_code: i32,
    pub stdout_path: String,
    pub stderr_path: String,
    pub jsonl_path: String,
    pub rows: u64,
}

/// Run every product scene, then the phase-attribution test.
///
/// A failing scene is recorded and the next one still runs: one broken scene is
/// not evidence that the others are.
pub fn run_suite(
    run_id: &str,
    _fingerprint: &str,
    out: &Path,
    repo_root: &Path,
) -> StageResult {
    let logs = out.join("logs");
    let runs = out.join("runs");
    if let Err(error) = std::fs::create_dir_all(&logs).and_then(|()| std::fs::create_dir_all(&runs)) {
        return StageResult::blocked(
            "product-baseline",
            "cannot create the output directories",
            error.to_string(),
        );
    }

    let mut results = Vec::new();
    let mut failures = Vec::new();
    for scene in crate::config::SCENES {
        let jsonl = runs.join(format!("product-{scene}.jsonl"));
        let run = run_scene(repo_root, &logs, scene, &jsonl);
        match &run {
            Ok(result) => {
                if result.exit_code != 0 {
                    failures.push(format!("{}: exit {}", result.scene, result.exit_code));
                }
                results.push(result.clone());
            }
            Err(error) => failures.push(format!("{scene}: {error}")),
        }
    }

    // Phase attribution: one extra test, kept separate from the scenes because it
    // answers a different question.
    let phase = run_test(
        repo_root,
        &logs,
        "phase-attribution",
        "the_resident_frame_cost_is_attributed_to_a_phase",
        None,
    );
    match &phase {
        Ok(result) if result.exit_code != 0 => {
            failures.push(format!("phase-attribution: exit {}", result.exit_code));
        }
        Err(error) => failures.push(format!("phase-attribution: {error}")),
        _ => {}
    }

    let mut evidence = Vec::new();
    for result in &results {
        evidence.push(result.stdout_path.clone());
        evidence.push(result.stderr_path.clone());
        if result.rows > 0 {
            evidence.push(result.jsonl_path.clone());
        }
    }
    if let Ok(result) = &phase {
        evidence.push(result.stdout_path.clone());
        evidence.push(result.stderr_path.clone());
    }

    let summary = if results.is_empty() && failures.len() == crate::config::SCENES.len() + 1 {
        format!("no product scene ran: {}", failures.join("; "))
    } else {
        let total_rows: u64 = results.iter().map(|result| result.rows).sum();
        format!(
            "{} scenes, {total_rows} raw rows, run_id {run_id}",
            results.len()
        )
    };

    if failures.is_empty() {
        StageResult::pass("product-baseline", summary, evidence)
    } else {
        let mut stage = StageResult::fail("product-baseline", summary, failures.join("; "));
        stage.evidence = evidence;
        stage
    }
}

/// Run one scene through the product test target.
pub fn run_scene(
    repo_root: &Path,
    logs: &Path,
    scene: &str,
    jsonl: &Path,
) -> Result<BaselineRun, String> {
    run_test(
        repo_root,
        logs,
        &format!("product-{scene}"),
        "the_product_path_is_benchmarked_against_t3_on_b0_to_b5_and_n5",
        Some((scene, jsonl)),
    )
}

/// Run one test name in the product crate with the task's exact features.
fn run_test(
    repo_root: &Path,
    logs: &Path,
    label: &str,
    test: &str,
    scene: Option<(&str, &Path)>,
) -> Result<BaselineRun, String> {
    let stdout_path = logs.join(format!("{label}.stdout.log"));
    let stderr_path = logs.join(format!("{label}.stderr.log"));
    let mut command = Command::new("cargo");
    command
        .current_dir(repo_root)
        .args([
            "test",
            "--release",
            "--locked",
            "-p",
            "matplotlib-gx-core",
            "--features",
            "gpu-text,experimental-depth,test-hooks",
            "--test",
            "gx_product_benchmark",
            test,
            "--",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("GX_GPU_TESTS", "1")
        .env("GX_BENCH_COMPLETION", "1");
    let jsonl_path = match scene {
        Some((scene_name, jsonl)) => {
            command.env("GX_BENCH_SCENE", scene_name);
            command.env("GX_BENCH_JSONL", jsonl);
            jsonl.display().to_string()
        }
        None => {
            command.env_remove("GX_BENCH_SCENE");
            command.env_remove("GX_BENCH_JSONL");
            String::new()
        }
    };

    let output = command
        .output()
        .map_err(|error| format!("spawn cargo test: {error}"))?;
    if let Some(parent) = stdout_path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("create logs: {error}"))?;
    }
    std::fs::write(&stdout_path, &output.stdout)
        .map_err(|error| format!("write {}: {error}", stdout_path.display()))?;
    std::fs::write(&stderr_path, &output.stderr)
        .map_err(|error| format!("write {}: {error}", stderr_path.display()))?;

    let rows = if jsonl_path.is_empty() {
        0
    } else {
        count_rows(Path::new(&jsonl_path))
    };

    Ok(BaselineRun {
        scene: label.to_string(),
        exit_code: output.status.code().unwrap_or(-1),
        stdout_path: stdout_path.display().to_string(),
        stderr_path: stderr_path.display().to_string(),
        jsonl_path,
        rows,
    })
}

/// Rows in a JSONL file, excluding the header line.
///
/// The product benchmark writes one header record with `"kind":"header"`, so it
/// is not a sample and is excluded from the sample count.
fn count_rows(path: &Path) -> u64 {
    let Ok(text) = std::fs::read_to_string(path) else {
        return 0;
    };
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.contains("\"kind\":\"header\""))
        .count() as u64
}

/// Status of the baseline stage, for the report's status table.
pub fn status_of(failures: usize) -> Status {
    if failures == 0 {
        Status::Pass
    } else {
        Status::Fail
    }
}
