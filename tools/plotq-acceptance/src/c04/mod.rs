//! C04 fixed-command integration acceptance. Reuses statuses, source identity,
//! execution receipts and resource gate; missing approval remains review-required.
mod assess;
mod collect;
mod commands;
mod image_inventory;
mod images;
mod performance;
mod profile;
mod receipt;
#[cfg(test)]
mod tests;
use crate::{Result, fresh_output};
use profile::Profile;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// Run the C04 subcommand. Plan never creates a device or launches a child.
pub fn execute(args: Vec<String>) -> Result<i32> {
    let mut args = args.into_iter();
    let operation = args
        .next()
        .ok_or("C04 operation required: plan/run/evaluate")?;
    let mut values = HashMap::new();
    let mut flags = collect::Flags::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--standard" | "--output" | "--evidence" => {
                let value = args.next().ok_or("C04 option needs a value")?;
                if value.starts_with("--") || values.insert(arg, value).is_some() {
                    return Err("duplicate/invalid C04 option".into());
                }
            }
            "--execute-tests" if !flags.tests => flags.tests = true,
            "--execute-surface" if !flags.surface => flags.surface = true,
            "--execute-images" if !flags.images => flags.images = true,
            "--execute-resources" if !flags.resources => flags.resources = true,
            "--execute-benchmarks" if !flags.benchmarks => flags.benchmarks = true,
            _ => return Err(format!("unknown C04 option {arg}").into()),
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("workspace unavailable")?;
    let standard = PathBuf::from(
        values
            .remove("--standard")
            .ok_or("C04 --standard required")?,
    );
    let profile = Profile::load(root, &standard)?;
    if operation == "plan" {
        if !values.is_empty() || flags.any() {
            return Err("C04 plan accepts only --standard".into());
        }
        println!(
            "CONFIG_VALID; NOT_AN_ACCEPTANCE_RESULT\nstandard={}\nexecution=NONE",
            profile.id
        );
        return Ok(0);
    }
    if operation != "run" && operation != "evaluate" {
        return Err("unknown C04 operation".into());
    }
    let output = PathBuf::from(values.remove("--output").ok_or("C04 --output required")?);
    let evidence = if operation == "evaluate" {
        if flags.any() {
            return Err("C04 evaluate cannot execute stages".into());
        }
        PathBuf::from(
            values
                .remove("--evidence")
                .ok_or("C04 --evidence required")?,
        )
    } else {
        output.clone()
    };
    if !values.is_empty() {
        return Err("unexpected C04 option".into());
    }
    fresh_output(&output)?;
    let output = output.canonicalize()?;
    let evidence = evidence.canonicalize()?;
    if operation == "run" {
        collect::run(root, &standard, &profile, &output, flags)?;
    }
    let report = assess::evaluate(root, &standard, &profile, &evidence)?;
    fs::write(
        output.join("acceptance.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    fs::write(
        output.join("acceptance.md"),
        format!(
            "# C04 acceptance\n\nStatus: {:?}\n\n{}\n",
            report.status,
            report
                .gates
                .iter()
                .map(|g| format!("- {}: {:?}: {}", g.id, g.status, g.details.join("; ")))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    )?;
    println!(
        "C04 status={:?} report={}",
        report.status,
        output.join("acceptance.json").display()
    );
    Ok(report.status.exit_code())
}
