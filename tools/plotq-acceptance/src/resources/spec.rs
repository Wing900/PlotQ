//! Static specification validation; never runs a probe.
use super::{ProbeSpec, SpecDash, SpecLine, SpecPath};

/// Mirror of the product's dash interval ceiling. The probe crate cannot
/// depend on the product here because this module is compiled by path in the
/// standalone experiment as well.
const MAX_DASH_INTERVALS: usize = 16;

/// Reject a spec that no probe run could satisfy. Never executes anything.
pub fn validate_spec(spec: &ProbeSpec) -> Result<(), String> {
    if !matches!(spec.schema_version, 1 | 2) {
        return Err("probe spec schema_version must be 1 or 2".into());
    }
    if spec.width == 0 || spec.height == 0 || !spec.dpi.is_finite() || spec.dpi <= 0.0 {
        return Err("probe spec target size or DPI is invalid".into());
    }
    if spec.rounds < 2 {
        return Err("probe spec needs at least two churn rounds".into());
    }
    if spec.rounds > 32 {
        return Err("probe spec rounds exceed the fixed ceiling of 32".into());
    }
    if !spec.width_points.is_finite() || spec.width_points <= 0.0 {
        return Err("probe spec width_points must be positive and finite".into());
    }
    if spec.view.iter().any(|value| !value.is_finite()) {
        return Err("probe spec view must be finite".into());
    }
    if !matches!(spec.cap.as_str(), "butt" | "square" | "round") {
        return Err("probe spec cap is not a supported style".into());
    }
    if !matches!(spec.join.as_str(), "miter" | "bevel" | "round") {
        return Err("probe spec join is not a supported style".into());
    }
    if spec.paths.is_empty() || spec.paths.len() > 32 {
        return Err("probe spec must declare between one and 32 paths".into());
    }
    if spec.paths.len() != spec.paths_alt.len() {
        return Err("probe spec update set must match the path count".into());
    }
    if spec.paths.len() + spec.lines.len() > 32 {
        return Err("probe spec declares more than 32 drawable objects".into());
    }
    let mut ids = std::collections::HashSet::new();
    for (path, alt) in spec.paths.iter().zip(&spec.paths_alt) {
        if !ids.insert(path.id) || path.id != alt.id {
            return Err("probe spec object ids must be unique and paired with updates".into());
        }
        validate_path(path)?;
        if path.commands.len() != alt.commands.len()
            || path
                .commands
                .iter()
                .zip(&alt.commands)
                .any(|(left, right)| left.code != right.code)
        {
            return Err("probe spec update set must keep the command layout".into());
        }
        validate_commands(&alt.commands)?;
    }
    if spec.schema_version == 1 {
        if !spec.lines.is_empty() || !spec.lines_alt.is_empty() {
            return Err("schema 1 does not accept Line2D coverage; use schema 2".into());
        }
        return Ok(());
    }
    validate_expanded(spec, &mut ids)
}

fn validate_expanded(
    spec: &ProbeSpec,
    ids: &mut std::collections::HashSet<u64>,
) -> Result<(), String> {
    if spec.lines.is_empty() {
        return Err("schema 2 requires at least one Line2D object".into());
    }
    if spec.lines.len() != spec.lines_alt.len() {
        return Err("probe spec line update set must match the line count".into());
    }
    if !spec
        .paths
        .iter()
        .any(|path| path.commands.iter().any(|command| command.code == "close"))
    {
        return Err("schema 2 requires at least one closed path".into());
    }
    if !spec.lines.iter().any(|line| line.dash.is_some()) {
        return Err("schema 2 requires at least one dashed line".into());
    }
    if !(2..=8).contains(&spec.create_close_iterations) {
        return Err("schema 2 create_close_iterations must be between 2 and 8".into());
    }
    for (line, alt) in spec.lines.iter().zip(&spec.lines_alt) {
        if !ids.insert(line.id) || line.id != alt.id {
            return Err("probe spec object ids must be unique and paired with updates".into());
        }
        validate_line(line)?;
        if line.points.len() != alt.points.len() || alt.dash != line.dash {
            return Err("probe spec line update set must keep length and dash layout".into());
        }
        if alt.points.iter().flatten().any(|value| !value.is_finite()) {
            return Err("probe spec line update coordinates must be finite".into());
        }
    }
    Ok(())
}

fn validate_path(path: &SpecPath) -> Result<(), String> {
    if !path.tolerance_px.is_finite() || path.tolerance_px <= 0.0 {
        return Err("probe spec tolerance must be positive and finite".into());
    }
    if path.commands.is_empty() || path.commands[0].code != "move" {
        return Err("probe spec path must start with a move".into());
    }
    validate_commands(&path.commands)
}

fn validate_commands(commands: &[super::types::SpecCommand]) -> Result<(), String> {
    for command in commands {
        let expected = match command.code.as_str() {
            "move" | "line" => 1,
            "curve" => 3,
            "close" => 0,
            other => return Err(format!("probe spec command {other} is unsupported")),
        };
        if command.points.len() != expected {
            return Err(format!(
                "probe spec command {} has {} points",
                command.code,
                command.points.len()
            ));
        }
        if command
            .points
            .iter()
            .flatten()
            .any(|value| !value.is_finite())
        {
            return Err("probe spec coordinates must be finite".into());
        }
    }
    Ok(())
}

fn validate_line(line: &SpecLine) -> Result<(), String> {
    if line.points.len() < 2 {
        return Err("probe spec line needs at least two points".into());
    }
    if line.points.iter().flatten().any(|value| !value.is_finite()) {
        return Err("probe spec line coordinates must be finite".into());
    }
    if let Some(dash) = &line.dash {
        validate_dash(dash)?;
    }
    Ok(())
}

fn validate_dash(dash: &SpecDash) -> Result<(), String> {
    if dash.pattern.is_empty() || dash.pattern.len() > MAX_DASH_INTERVALS {
        return Err("probe spec dash pattern length is outside the supported range".into());
    }
    if dash
        .pattern
        .iter()
        .any(|value| !value.is_finite() || *value < 0.0)
    {
        return Err("probe spec dash values must be finite and nonnegative".into());
    }
    if dash.pattern.iter().sum::<f64>() <= 0.0 {
        return Err("probe spec dash period must be positive".into());
    }
    if !dash.offset.is_finite() {
        return Err("probe spec dash offset must be finite".into());
    }
    if !matches!(dash.cap.as_str(), "butt" | "square" | "round") {
        return Err("probe spec dash cap is not a supported style".into());
    }
    if !matches!(dash.join.as_str(), "miter" | "bevel" | "round") {
        return Err("probe spec dash join is not a supported style".into());
    }
    if !dash.miter_limit.is_finite() || dash.miter_limit < 1.0 {
        return Err("probe spec dash miter_limit must be finite and at least 1".into());
    }
    Ok(())
}
