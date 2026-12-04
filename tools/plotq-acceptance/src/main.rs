//! Fixed-command acceptance CLI. Plan validates configuration, never acceptance.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use plotq_acceptance::resource_exec::{self, ExecutionStatus};
use plotq_acceptance::{ExecutionFlags, Standard, evaluate, fresh_output, run, write_report};

fn usage() -> &'static str {
    "cargo accept plan --standard <path> | evaluate --standard <path> --evidence <dir> --output <NEW-dir> | run --standard <path> --output <NEW-dir> [--execute-tests] [--execute-images] [--execute-benchmarks] | resources --standard <path> --output <NEW-dir> [--execute]\n\nC04: cargo accept c04 plan/run/evaluate --standard <path> [--output <NEW-dir>] [--evidence <dir>] [--execute-tests] [--execute-surface] [--execute-images] [--execute-resources] [--execute-benchmarks]\n\nGPU line profiles: gpu-line-v2, gpu-line-round-v2 and gpu-line-square-v1 use render completion without readback; v1 profiles retain historical readback semantics. Default run executes engineering checks only. Resource probe execution requires `resources --execute`; plan, evaluate and run never start it. Resource exit codes: 0 PASS, 1 FAIL, 2 REVIEW_REQUIRED, 3 NOT_RUN, 4 UNSUPPORTED, 5 TIMEOUT, 6 MISSING_RESULT, 7 STALE, 8 TAMPERED, 64 CONFIG_ERROR, 70 TOOL_ERROR."
}

fn main() {
    let code = match execute() {
        Ok(code) => code,
        Err((code, message)) => {
            eprintln!("{message}\n{}", usage());
            code
        }
    };
    std::process::exit(code);
}

fn execute() -> std::result::Result<i32, (i32, String)> {
    let mut args = std::env::args().skip(1);
    let operation = args.next().ok_or((64, usage().into()))?;
    if operation == "c04" {
        return plotq_acceptance::c04::execute(args.collect())
            .map_err(|error| (64, error.to_string()));
    }
    if !matches!(
        operation.as_str(),
        "plan" | "evaluate" | "run" | "resources"
    ) {
        return Err((64, "unknown operation".into()));
    }
    let mut values = HashMap::new();
    let mut flags = ExecutionFlags::default();
    let mut execute_resources = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--standard" | "--evidence" | "--output" => {
                let value = args
                    .next()
                    .ok_or((64, format!("missing value for {arg}")))?;
                if value.starts_with("--") || values.insert(arg.clone(), value).is_some() {
                    return Err((64, format!("invalid/duplicate {arg}")));
                }
            }
            "--execute-tests" if operation == "run" && !flags.tests => flags.tests = true,
            "--execute-images" if operation == "run" && !flags.images => flags.images = true,
            "--execute-benchmarks" if operation == "run" && !flags.benchmarks => {
                flags.benchmarks = true
            }
            "--execute" if operation == "resources" && !execute_resources => {
                execute_resources = true
            }
            _ => {
                return Err((
                    64,
                    format!("unknown, repeated or unauthorized option {arg}"),
                ));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or((70, "workspace root unavailable".into()))?;
    let standard_path = PathBuf::from(
        values
            .remove("--standard")
            .ok_or((64, "--standard required".into()))?,
    );
    let standard = Standard::load(&standard_path).map_err(|error| (64, error.to_string()))?;
    if operation == "plan" {
        if !values.is_empty() {
            return Err((64, "plan accepts only --standard".into()));
        }
        if plotq_acceptance::is_gpu_line_profile(&standard.id) {
            plotq_acceptance::validate_gpu_line_inputs(root, &standard)
                .map_err(|error| (64, error.to_string()))?;
        }
        println!(
            "CONFIG_VALID; NOT_AN_ACCEPTANCE_RESULT\nstandard={}\nscope={}\nrequired_gates={:?}\nexecution=NONE\nDefault run: engineering checks only. Tests, images and benchmarks require explicit flags. Resource evidence is inspected when configured; probe execution requires `resources --execute`.",
            standard.id, standard.scope, standard.required_gates
        );
        return Ok(0);
    }
    let output = PathBuf::from(
        values
            .remove("--output")
            .ok_or((64, "--output required".into()))?,
    );
    let output = if output.is_absolute() {
        output
    } else {
        std::env::current_dir()
            .map_err(|e| (70, e.to_string()))?
            .join(output)
    };
    let output = std::path::absolute(&output).map_err(|e| (64, e.to_string()))?;
    let evidence = match values.remove("--evidence") {
        Some(path) => Some(std::path::absolute(path).map_err(|e| (64, e.to_string()))?),
        None => None,
    };
    if !values.is_empty()
        || (operation == "evaluate" && evidence.is_none())
        || (operation == "run" && evidence.is_some())
        || (operation == "resources" && evidence.is_some())
    {
        return Err((64, "invalid operation options".into()));
    }
    if output.exists() {
        return Err((64, "output already exists; refusing overwrite".into()));
    }
    if let Some(evidence) = &evidence {
        if !evidence.is_dir() {
            return Err((64, "evidence must be a directory".into()));
        }
        let canonical_evidence =
            std::fs::canonicalize(evidence).map_err(|e| (64, e.to_string()))?;
        let canonical_parent = std::fs::canonicalize(
            output
                .parent()
                .ok_or((64, "output parent missing".into()))?,
        )
        .map_err(|e| (64, e.to_string()))?;
        if canonical_parent.starts_with(&canonical_evidence) {
            return Err((64, "output must be outside evidence tree".into()));
        }
    }
    fresh_output(&output).map_err(|error| (64, error.to_string()))?;
    if operation == "resources" {
        return resources(&standard, &standard_path, &output, execute_resources);
    }
    let result = if operation == "evaluate" {
        evaluate(
            root,
            &standard_path,
            &standard,
            evidence.as_deref().ok_or((64, "evidence missing".into()))?,
        )
    } else {
        run(root, &standard_path, &standard, &output, flags)
    };
    let report = match result {
        Ok(report) => report,
        Err(error) => {
            let message = error.to_string();
            let _=std::fs::write(output.join("runner-error.json"),serde_json::to_vec_pretty(&serde_json::json!({"schema_version":1,"status":"INTERNAL_ERROR","exit_code":70,"standard_id":standard.id,"scope":standard.scope,"error":message,"note":"Evaluation incomplete; logs and any incremental receipt are preserved. No acceptance PASS."})).unwrap_or_default());
            let _ = std::fs::write(
                output.join("summary.md"),
                format!(
                    "# Acceptance incomplete\n\nScope: {}\n\nINTERNAL_ERROR (70): {}\n\nNo acceptance result; inspect runner-error.json and logs.\n",
                    standard.scope, message
                ),
            );
            return Err((70, message));
        }
    };
    let code = report.status.exit_code();
    write_report(&report, &output).map_err(|error| (70, error.to_string()))?;
    println!(
        "standard={} scope={} status={:?} report={}",
        report.standard_id,
        report.scope,
        report.status,
        output.join("acceptance.json").display()
    );
    Ok(code)
}

fn resources(
    standard: &Standard,
    standard_path: &Path,
    output: &Path,
    execute: bool,
) -> std::result::Result<i32, (i32, String)> {
    if !execute {
        let details =
            vec!["Resource probe execution was not authorized; pass --execute to run it.".into()];
        let _ = std::fs::write(
            output.join("resource-execution.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schema_version": 1,
                "status": ExecutionStatus::NotAuthorized.id(),
                "exit_code": ExecutionStatus::NotAuthorized.exit_code(),
                "note": "No probe, build, GPU device or renderer was started."
            }))
            .unwrap_or_default(),
        );
        resource_exec::write_resource_report(
            output,
            plotq_acceptance::Status::NotRun,
            ExecutionStatus::NotAuthorized.exit_code(),
            &details,
        )
        .map_err(|error| (70, error.to_string()))?;
        println!(
            "standard={} resources=NOT_RUN exit={} report={}",
            standard.id,
            ExecutionStatus::NotAuthorized.exit_code(),
            output.join("resources.json").display()
        );
        return Ok(ExecutionStatus::NotAuthorized.exit_code());
    }
    if standard.resources.is_none() {
        return Err((64, "standard does not configure a resource probe".into()));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or((70, "workspace root unavailable".into()))?;
    let receipt = resource_exec::execute(root, standard_path, standard, output)
        .map_err(|error| (64, error.to_string()))?;
    let status = receipt.status();
    if status == ExecutionStatus::Executed {
        let (gate, details) =
            resource_exec::resource_verdict(root, standard_path, standard, output)
                .map_err(|error| (70, error.to_string()))?;
        let code = gate.exit_code();
        resource_exec::write_resource_report(output, gate, code, &details)
            .map_err(|error| (70, error.to_string()))?;
        println!(
            "standard={} resources={:?} status={:?} exit={} report={}",
            standard.id,
            status.id(),
            gate,
            code,
            output.join("resources.json").display()
        );
        return Ok(code);
    }
    let gate = status
        .acceptance_status()
        .unwrap_or(plotq_acceptance::Status::Fail);
    let mut details = receipt.mismatches().to_vec();
    if !receipt.note().is_empty() {
        details.push(receipt.note().into());
    }
    resource_exec::write_resource_report(output, gate, receipt.exit_code(), &details)
        .map_err(|error| (70, error.to_string()))?;
    println!(
        "standard={} resources={} status={:?} exit={} report={}",
        standard.id,
        status.id(),
        gate,
        receipt.exit_code(),
        output.join("resources.json").display()
    );
    Ok(receipt.exit_code())
}
