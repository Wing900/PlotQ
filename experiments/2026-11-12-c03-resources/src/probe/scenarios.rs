//! Expanded resource lifecycle sequences, using the shared observation helpers.
use super::{
    DRAW_TIMEOUT, build_line, build_path_data, counters, dash_for, draw_line, draw_path, idle_step,
    manual_step, new_renderer, scenario, step_from_phase, style, working_set, zigzag,
};
use crate::resources::ProbeSpec;
use crate::resources::types::ScenarioRecord;
use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineUpdate, Path2D, PathId, PathUpdate},
    render::{
        RendererConfig,
        primitives::stroke::{LineAppearance, LineRenderRequest, LineView},
    },
};
use std::error::Error;

pub(super) fn run_scenarios(
    spec: &ProbeSpec,
    view: LineView,
    appearance: LineAppearance,
    options: RendererConfig,
) -> Result<(Vec<ScenarioRecord>, Vec<String>), Box<dyn Error>> {
    let width_points = spec.width_points;
    let mut records = Vec::new();

    // Line2D lifecycle: cold, identical redraw, data update, remove, recreate.
    let first_line = spec.lines.first().ok_or("schema 2 needs a line")?;
    let first_alt = spec
        .lines_alt
        .iter()
        .find(|line| line.id == first_line.id)
        .ok_or("line update set is incomplete")?;
    let mut line = build_line(first_line, width_points)?;
    let mut renderer = new_renderer(options)?;
    let mut steps = Vec::new();
    draw_line(&mut renderer, &line, view, appearance, None)?;
    steps.push(step_from_phase("cold", &counters(&renderer, "cold", &[])?));
    draw_line(&mut renderer, &line, view, appearance, None)?;
    steps.push(step_from_phase(
        "steady",
        &counters(&renderer, "steady", &[])?,
    ));
    line.commit(
        LineUpdate::new(line.revisions().commit)
            .with_data(LineData::from_points(first_alt.points.clone())),
    )?;
    draw_line(&mut renderer, &line, view, appearance, None)?;
    steps.push(step_from_phase(
        "update",
        &counters(&renderer, "update", &[])?,
    ));
    if !renderer.remove_line(line.id()) {
        return Err("Line2D scenario remove_line reported no entry".into());
    }
    steps.push(idle_step("remove", &renderer)?);
    let replacement = build_line(first_line, width_points)?;
    draw_line(&mut renderer, &replacement, view, appearance, None)?;
    steps.push(step_from_phase(
        "recreate",
        &counters(&renderer, "recreate", &[])?,
    ));
    drop(renderer);
    records.push(scenario("line2d", 1, steps));

    // Dash lifecycle: cold tessellation, free steady redraw, update retessellation.
    let dashed = spec
        .lines
        .iter()
        .find(|line| line.dash.is_some())
        .ok_or("schema 2 needs a dashed line")?;
    let dashed_alt = spec
        .lines_alt
        .iter()
        .find(|line| line.id == dashed.id)
        .ok_or("dash update set is incomplete")?;
    let dash = dash_for(dashed)?.ok_or("dash pattern missing")?;
    let mut dashed_line = build_line(dashed, width_points)?;
    let mut renderer = new_renderer(options)?;
    let mut steps = Vec::new();
    draw_line(&mut renderer, &dashed_line, view, appearance, Some(dash))?;
    steps.push(step_from_phase("cold", &counters(&renderer, "cold", &[])?));
    draw_line(&mut renderer, &dashed_line, view, appearance, Some(dash))?;
    steps.push(step_from_phase(
        "steady",
        &counters(&renderer, "steady", &[])?,
    ));
    dashed_line.commit(
        LineUpdate::new(dashed_line.revisions().commit)
            .with_data(LineData::from_points(dashed_alt.points.clone())),
    )?;
    draw_line(&mut renderer, &dashed_line, view, appearance, Some(dash))?;
    steps.push(step_from_phase(
        "update",
        &counters(&renderer, "update", &[])?,
    ));
    if !renderer.remove_line(dashed_line.id()) {
        return Err("dash scenario remove_line reported no entry".into());
    }
    steps.push(idle_step("remove", &renderer)?);
    drop(renderer);
    records.push(scenario("dash", 1, steps));

    // Closed curve lifecycle.
    let curve_index = spec
        .paths
        .iter()
        .position(|path| path.commands.iter().any(|command| command.code == "close"))
        .ok_or("schema 2 needs a closed path")?;
    let curve_spec = &spec.paths[curve_index];
    let curve_alt = &spec.paths_alt[curve_index];
    let mut path = Path2D::new(
        PathId::new(curve_spec.id),
        build_path_data(curve_spec)?,
        style(width_points),
    )?;
    let mut renderer = new_renderer(options)?;
    let mut steps = Vec::new();
    draw_path(&mut renderer, &path, curve_spec, view, appearance)?;
    steps.push(step_from_phase(
        "cold",
        &counters(&renderer, "cold", std::slice::from_ref(&path))?,
    ));
    draw_path(&mut renderer, &path, curve_spec, view, appearance)?;
    steps.push(step_from_phase(
        "steady",
        &counters(&renderer, "steady", std::slice::from_ref(&path))?,
    ));
    path.commit(PathUpdate::new(path.revisions().commit).with_data(build_path_data(curve_alt)?))?;
    draw_path(&mut renderer, &path, curve_spec, view, appearance)?;
    steps.push(step_from_phase(
        "update",
        &counters(&renderer, "update", std::slice::from_ref(&path))?,
    ));
    renderer.clear_line_resources();
    steps.push(idle_step("clear", &renderer)?);
    drop(renderer);
    records.push(scenario("curve_close", 1, steps));

    // Logical capacity: grow replaces buffers, shrink and same-size reuse do not.
    let mut capped = Line2D::new(
        LineId::new(90_001),
        LineData::from_points(zigzag(8, 1.0, 9.0)),
        style(width_points),
    )?;
    let mut renderer = new_renderer(options)?;
    let mut steps = Vec::new();
    draw_line(&mut renderer, &capped, view, appearance, None)?;
    steps.push(step_from_phase(
        "small",
        &counters(&renderer, "small", &[])?,
    ));
    capped.commit(
        LineUpdate::new(capped.revisions().commit)
            .with_data(LineData::from_points(zigzag(64, 1.0, 9.0))),
    )?;
    draw_line(&mut renderer, &capped, view, appearance, None)?;
    steps.push(step_from_phase("grow", &counters(&renderer, "grow", &[])?));
    capped.commit(
        LineUpdate::new(capped.revisions().commit)
            .with_data(LineData::from_points(zigzag(8, 1.5, 8.5))),
    )?;
    draw_line(&mut renderer, &capped, view, appearance, None)?;
    steps.push(step_from_phase(
        "shrink",
        &counters(&renderer, "shrink", &[])?,
    ));
    capped.commit(
        LineUpdate::new(capped.revisions().commit)
            .with_data(LineData::from_points(zigzag(8, 2.0, 8.0))),
    )?;
    draw_line(&mut renderer, &capped, view, appearance, None)?;
    steps.push(step_from_phase(
        "reuse",
        &counters(&renderer, "reuse", &[])?,
    ));
    drop(renderer);
    records.push(scenario("capacity", 1, steps));

    // Remove one object, clear the rest, then draw an empty frame.
    let line_a = Line2D::new(
        LineId::new(91_001),
        LineData::from_points(zigzag(16, 1.0, 9.0)),
        style(width_points),
    )?;
    let line_b = Line2D::new(
        LineId::new(91_002),
        LineData::from_points(zigzag(16, 9.0, 1.0)),
        style(width_points),
    )?;
    let mut renderer = new_renderer(options)?;
    let mut steps = Vec::new();
    let requests = [
        LineRenderRequest {
            line: &line_a,
            view,
            appearance,
            dash: None,
        },
        LineRenderRequest {
            line: &line_b,
            view,
            appearance,
            dash: None,
        },
    ];
    renderer.draw_frame_with_paths(&requests, &[])?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    steps.push(step_from_phase("draw", &counters(&renderer, "draw", &[])?));
    if !renderer.remove_line(line_a.id()) {
        return Err("remove/clear scenario remove_line reported no entry".into());
    }
    steps.push(idle_step("remove", &renderer)?);
    renderer.clear_line_resources();
    steps.push(idle_step("clear", &renderer)?);
    renderer.draw_frame_with_paths(&[], &[])?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    steps.push(step_from_phase(
        "empty",
        &counters(&renderer, "empty", &[])?,
    ));
    drop(renderer);
    records.push(scenario("remove_clear", 2, steps));

    // Two independent renderers; clearing one must not affect the other.
    let multi_a = Line2D::new(
        LineId::new(92_001),
        LineData::from_points(zigzag(16, 1.0, 9.0)),
        style(width_points),
    )?;
    let multi_b = Line2D::new(
        LineId::new(92_002),
        LineData::from_points(zigzag(16, 9.0, 1.0)),
        style(width_points),
    )?;
    let mut renderer_a = new_renderer(options)?;
    let mut renderer_b = new_renderer(options)?;
    let mut steps = Vec::new();
    draw_line(&mut renderer_a, &multi_a, view, appearance, None)?;
    steps.push(step_from_phase(
        "a_cold",
        &counters(&renderer_a, "a_cold", &[])?,
    ));
    draw_line(&mut renderer_b, &multi_b, view, appearance, None)?;
    steps.push(step_from_phase(
        "b_cold",
        &counters(&renderer_b, "b_cold", &[])?,
    ));
    renderer_a.clear_line_resources();
    steps.push(idle_step("a_clear", &renderer_a)?);
    draw_line(&mut renderer_b, &multi_b, view, appearance, None)?;
    steps.push(step_from_phase(
        "b_draw",
        &counters(&renderer_b, "b_draw", &[])?,
    ));
    drop(renderer_a);
    drop(renderer_b);
    records.push(scenario("multi_renderer", 2, steps));

    // Repeated create/draw/drop. Drop releases handles; VRAM reclamation is
    // driver-timed and deliberately not reported as an immediate zero.
    let mut steps = Vec::new();
    for _ in 0..spec.create_close_iterations {
        let mut renderer = new_renderer(options)?;
        let line = build_line(first_line, width_points)?;
        draw_line(&mut renderer, &line, view, appearance, None)?;
        let mut step = step_from_phase(
            "create_draw_drop",
            &counters(&renderer, "create_draw_drop", &[])?,
        );
        step.rss_bytes = working_set().ok();
        steps.push(step);
        drop(renderer);
    }
    let mut after = manual_step("after_drop", 0, working_set().ok());
    after.rss_bytes = working_set().ok();
    steps.push(after);
    records.push(scenario(
        "create_close",
        spec.create_close_iterations,
        steps,
    ));

    let notes = vec![
        "RSS values are process working-set samples, not VRAM; they aggregate every live renderer.".into(),
        "Dropping a renderer releases wgpu handles, while driver VRAM reclamation is deferred and not measured here.".into(),
        "Line buffer capacity is inferred from buffer_creations; the current product does not expose resident line capacity.".into(),
        "GPU in-flight submission references are not exposed; every recorded draw waits for its submission before sampling.".into(),
    ];
    Ok((records, notes))
}
