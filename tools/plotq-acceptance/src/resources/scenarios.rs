//! Expanded lifecycle evidence rules. No probe execution occurs here.
use super::{ProbeResult, ProbeSpec, REQUIRED_SCENARIOS, ScenarioRecord, ScenarioStep};

pub(super) fn check_scenarios(
    failed: &mut Vec<String>,
    details: &mut Vec<String>,
    result: &ProbeResult,
    spec: &ProbeSpec,
) {
    let mut seen = std::collections::HashSet::new();
    for scenario in &result.scenarios {
        if !seen.insert(scenario.id.as_str()) {
            failed.push(format!("scenario {}: duplicate record", scenario.id));
        }
    }
    for id in REQUIRED_SCENARIOS {
        if !seen.contains(id) {
            failed.push(format!("scenario {id}: missing required record"));
        }
    }
    let Some(line2d) = find_scenario(result, "line2d") else {
        return;
    };
    if let Some(cold) = step(failed, line2d, "cold") {
        check_step(
            failed,
            line2d,
            cold,
            "cold",
            cold.buffer_creations > 0 && cold.draw_calls > 0 && cold.point_upload_bytes > 0,
        );
    }
    if let Some(steady) = step(failed, line2d, "steady") {
        check_step(
            failed,
            line2d,
            steady,
            "steady",
            steady.buffer_creations == 0
                && steady.point_upload_bytes == 0
                && steady.data_point_scans == 0
                && steady.draw_calls > 0,
        );
    }
    if let Some(update) = step(failed, line2d, "update") {
        check_step(
            failed,
            line2d,
            update,
            "update",
            update.buffer_creations == 0
                && update.point_upload_bytes > 0
                && update.data_point_scans > 0,
        );
    }
    if let Some(remove) = step(failed, line2d, "remove") {
        check_step(failed, line2d, remove, "remove", remove.resident == 0);
    }
    if let Some(recreate) = step(failed, line2d, "recreate") {
        check_step(
            failed,
            line2d,
            recreate,
            "recreate",
            recreate.buffer_creations > 0 && recreate.draw_calls > 0,
        );
    }

    if let Some(dash) = find_scenario(result, "dash") {
        if let Some(cold) = step(failed, dash, "cold") {
            check_step(
                failed,
                dash,
                cold,
                "cold",
                cold.dash_tessellations > 0 && cold.dash_upload_bytes > 0 && cold.draw_calls > 0,
            );
        }
        if let Some(steady) = step(failed, dash, "steady") {
            check_step(
                failed,
                dash,
                steady,
                "steady",
                steady.dash_tessellations == 0 && steady.dash_upload_bytes == 0,
            );
        }
        if let Some(update) = step(failed, dash, "update") {
            check_step(
                failed,
                dash,
                update,
                "update",
                update.dash_tessellations > 0 && update.dash_upload_bytes > 0,
            );
        }
    }

    if let Some(curve) = find_scenario(result, "curve_close") {
        if let Some(cold) = step(failed, curve, "cold") {
            check_step(
                failed,
                curve,
                cold,
                "cold",
                cold.curve_expansions > 0 && cold.draw_calls > 0,
            );
        }
        if let Some(steady) = step(failed, curve, "steady") {
            check_step(
                failed,
                curve,
                steady,
                "steady",
                steady.curve_expansions == 0,
            );
        }
        if let Some(update) = step(failed, curve, "update") {
            check_step(
                failed,
                curve,
                update,
                "update",
                update.curve_expansions == 1,
            );
        }
    }

    if let Some(capacity) = find_scenario(result, "capacity") {
        for action in ["small", "grow", "shrink", "reuse"] {
            if let Some(entry) = step(failed, capacity, action) {
                let ok = match action {
                    "small" | "grow" => entry.buffer_creations > 0,
                    "shrink" | "reuse" => {
                        entry.buffer_creations == 0 && entry.point_upload_bytes > 0
                    }
                    _ => false,
                } && entry.resident == 1;
                check_step(failed, capacity, entry, action, ok);
            }
        }
    }

    if let Some(remove) = find_scenario(result, "remove_clear") {
        if let Some(draw) = step(failed, remove, "draw") {
            check_step(failed, remove, draw, "draw", draw.resident == 2);
        }
        if let Some(one) = step(failed, remove, "remove") {
            check_step(failed, remove, one, "remove", one.resident == 1);
        }
        if let Some(clear) = step(failed, remove, "clear") {
            check_step(failed, remove, clear, "clear", clear.resident == 0);
        }
        if let Some(empty) = step(failed, remove, "empty") {
            check_step(
                failed,
                remove,
                empty,
                "empty",
                empty.resident == 0 && empty.draw_calls == 0,
            );
        }
    }

    if let Some(multi) = find_scenario(result, "multi_renderer") {
        for action in ["a_cold", "b_cold", "a_clear", "b_draw"] {
            if let Some(entry) = step(failed, multi, action) {
                let ok = match action {
                    "a_cold" | "b_cold" | "b_draw" => entry.draw_calls > 0 && entry.resident > 0,
                    "a_clear" => entry.resident == 0,
                    _ => false,
                };
                check_step(failed, multi, entry, action, ok);
            }
        }
    }

    if let Some(create) = find_scenario(result, "create_close") {
        if let Some(after) = step(failed, create, "after_drop") {
            check_step(
                failed,
                create,
                after,
                "after_drop",
                after.resident == 0 && after.draw_calls == 0,
            );
        }
        let iterations = create
            .steps
            .iter()
            .filter(|entry| entry.action == "create_draw_drop")
            .count();
        if iterations != spec.create_close_iterations as usize {
            failed.push(format!(
                "scenario create_close: recorded {iterations} create/draw/drop steps, spec requires {}",
                spec.create_close_iterations
            ));
        }
        for entry in create
            .steps
            .iter()
            .filter(|entry| entry.action == "create_draw_drop")
        {
            check_step(
                failed,
                create,
                entry,
                "create_draw_drop",
                entry.buffer_creations > 0 && entry.draw_calls > 0,
            );
        }
    }
    details.push(format!(
        "expanded scenarios: {} recorded, {} required",
        result.scenarios.len(),
        REQUIRED_SCENARIOS.len()
    ));
}

fn find_scenario<'a>(result: &'a ProbeResult, id: &str) -> Option<&'a ScenarioRecord> {
    result.scenarios.iter().find(|scenario| scenario.id == id)
}

fn step<'a>(
    failed: &mut Vec<String>,
    scenario: &'a ScenarioRecord,
    action: &str,
) -> Option<&'a ScenarioStep> {
    let found = scenario.steps.iter().find(|entry| entry.action == action);
    if scenario
        .steps
        .iter()
        .filter(|entry| entry.action == action)
        .count()
        > 1
    {
        failed.push(format!("scenario {}: duplicate step {action}", scenario.id));
    }
    if found.is_none() {
        failed.push(format!("scenario {}: missing step {action}", scenario.id));
    }
    found
}

fn check_step(
    failed: &mut Vec<String>,
    scenario: &ScenarioRecord,
    entry: &ScenarioStep,
    action: &str,
    ok: bool,
) {
    if !ok {
        failed.push(format!(
            "scenario {}.{action}: buffers {}, draws {}, point bytes {}, scans {}, expansions {}, dash tessellations {}, dash bytes {}, resident {}",
            scenario.id,
            entry.buffer_creations,
            entry.draw_calls,
            entry.point_upload_bytes,
            entry.data_point_scans,
            entry.curve_expansions,
            entry.dash_tessellations,
            entry.dash_upload_bytes,
            entry.resident
        ));
    }
}
