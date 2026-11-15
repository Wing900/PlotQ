//! C04 gate decisions; missing, stale, failed and pending evidence stay distinct.
use super::{collect::stage_ok, profile::Profile, receipt::Receipt};
use crate::{GateOutcome, Result, Status, aggregate};
use serde::Serialize;
use serde_json::Value;
use std::{fs, path::Path};
#[derive(Serialize)]
pub(super) struct Report {
    pub schema_version: u32,
    pub standard: String,
    pub status: Status,
    pub source_sha256: String,
    pub gates: Vec<GateOutcome>,
}
fn outcome(id: &str, result: Result<(Status, Vec<String>)>) -> GateOutcome {
    let (status, details) = match result {
        Ok(value) => value,
        Err(error) => (Status::Fail, vec![error.to_string()]),
    };
    GateOutcome {
        id: id.into(),
        required: true,
        status,
        details,
    }
}
pub(super) fn evaluate(
    root: &Path,
    standard: &Path,
    profile: &Profile,
    evidence: &Path,
) -> Result<Report> {
    if !evidence.join("c04-receipt.json").is_file() {
        let gates = vec![outcome(
            "execution",
            Ok((Status::NotRun, vec!["C04 execution receipt missing".into()])),
        )];
        return Ok(Report {
            schema_version: 1,
            standard: profile.id.clone(),
            status: Status::NotRun,
            source_sha256: String::new(),
            gates,
        });
    }
    let receipt: Receipt = serde_json::from_slice(&fs::read(evidence.join("c04-receipt.json"))?)?;
    let mut gates = Vec::new();
    if let Err(error) = receipt.verify(root, standard, profile, evidence) {
        gates.push(outcome("provenance", Err(error)));
    } else {
        for id in [
            "engineering",
            "semantics",
            "surface",
            "images",
            "resources",
            "performance",
        ] {
            let Some(stage) = receipt.stages.iter().find(|stage| stage.id == id) else {
                gates.push(outcome(
                    id,
                    Ok((Status::NotRun, vec!["C04 phase was not executed".into()])),
                ));
                continue;
            };
            if !stage_ok(stage) {
                gates.push(outcome(id, Err("C04 command failed or timed out".into())));
                continue;
            }
            let result = match id {
                "engineering" => Ok((
                    Status::Pass,
                    vec!["Fixed format, build and strict lint commands completed".into()],
                )),
                "semantics" => semantics(evidence, stage),
                "surface" => surface(evidence),
                "images" => super::images::inspect(root, evidence, profile),
                "resources" => resources(root, evidence, profile),
                "performance" => super::performance::inspect(evidence, profile),
                _ => Err("unknown C04 phase".into()),
            };
            gates.push(outcome(id, result));
        }
    }
    let status = aggregate(&gates)?;
    Ok(Report {
        schema_version: 1,
        standard: profile.id.clone(),
        status,
        source_sha256: receipt.source_before,
        gates,
    })
}
fn semantics(evidence: &Path, stage: &super::receipt::Stage) -> Result<(Status, Vec<String>)> {
    if stage.commands.len() != 5 {
        return Err("C04 semantic command inventory incomplete".into());
    }
    let mut passed = 0;
    for command in &stage.commands {
        let text = fs::read_to_string(evidence.join(&command.stdout_path))?;
        let count = text
            .lines()
            .filter(|line| line.starts_with("test result: ok."))
            .filter_map(|line| {
                line.split_whitespace()
                    .nth(3)
                    .and_then(|v| v.parse::<u64>().ok())
            })
            .sum::<u64>();
        if count == 0 {
            return Err("C04 semantic execution has no nonzero tests".into());
        }
        passed += count;
    }
    Ok((
        Status::Pass,
        vec![format!(
            "{passed} passed across five command groups, including ignored DX12 and stroke regression"
        )],
    ))
}
fn surface(evidence: &Path) -> Result<(Status, Vec<String>)> {
    let report: Value = serde_json::from_slice(&fs::read(evidence.join("surface.json"))?)?;
    check_surface_report(&report)
}
pub(super) fn check_surface_report(report: &Value) -> Result<(Status, Vec<String>)> {
    if report["status"] != "PASS"
        || report["completed_phases"] != 20
        || report["pixel_readback_calls"] != 0
    {
        return Err("C04 Surface lifecycle incomplete".into());
    }
    let records = report["records"]
        .as_array()
        .ok_or("Surface records missing")?;
    if records.len() != 20 {
        return Err("Surface phase inventory differs".into());
    }
    for phase in 0..20 {
        let row = records
            .iter()
            .find(|r| r["phase"].as_u64() == Some(phase))
            .ok_or("Surface phase missing")?;
        if row["route"] == "depth" && (row["present_passes"] != 1 || row["submits"] != 1) {
            return Err("Surface submit/present contract differs".into());
        }
    }
    let row = |phase| {
        records
            .iter()
            .find(|row| row["phase"].as_u64() == Some(phase))
            .ok_or("Surface phase missing")
    };
    if row(4)?["submitted"] != false
        || row(4)?["suspended"] != true
        || row(19)?["live_leases"] != 0
        || row(19)?["retired_ranges"] != 0
        || row(17)?["scans"] != 0
        || row(17)?["point_upload_bytes"] != 0
        || row(17)?["lookup_delta"] != 0
        || row(9)?["route"] != "composite"
        || row(11)?["route"] != "opaque"
        || row(7)?["instances"] != 0
        || row(8)?["instances"] != 3
    {
        return Err("Surface suspend, retirement, route or residency invariant failed".into());
    }
    Ok((Status::Pass,vec!["20 real DX12 Surface phases, zero readback; resize/suspend/restore, route switching and retirement verified".into()]))
}
fn resources(root: &Path, evidence: &Path, profile: &Profile) -> Result<(Status, Vec<String>)> {
    let path = crate::workspace_path(root, &profile.resources_standard.path)?;
    let standard = crate::Standard::load(&path)?;
    crate::resource_exec::resource_verdict(root, &path, &standard, &evidence.join("resources"))
}
