//! Static specification validation; never runs a probe.
use super::ProbeSpec;

/// Reject a spec that no probe run could satisfy. Never executes anything.
pub fn validate_spec(spec: &ProbeSpec) -> Result<(), String> {
    if spec.schema_version != 1 {
        return Err("probe spec schema_version must be 1".into());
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
    let mut ids = std::collections::HashSet::new();
    for (path, alt) in spec.paths.iter().zip(&spec.paths_alt) {
        if !ids.insert(path.id) || path.id != alt.id {
            return Err("probe spec path ids must be unique and paired with the update set".into());
        }
        if !path.tolerance_px.is_finite()
            || path.tolerance_px <= 0.0
            || alt.tolerance_px != path.tolerance_px
        {
            return Err("probe spec tolerance must be positive and finite".into());
        }
        if path.commands.is_empty() || path.commands[0].code != "move" {
            return Err("probe spec path must start with a move".into());
        }
        if path.commands.len() != alt.commands.len()
            || path
                .commands
                .iter()
                .zip(&alt.commands)
                .any(|(left, right)| left.code != right.code)
        {
            return Err("probe spec update set must keep the command layout".into());
        }
        for command in path.commands.iter().chain(&alt.commands) {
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
    }
    Ok(())
}
