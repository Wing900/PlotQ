//! GPU probe for the resource-lifecycle runner.
//!
//! Uses only public product APIs: `draw_frame_with_paths`, `draw_line`,
//! `draw_path`, `wait_for_last_draw`, `last_line_stats`, `resident_line_count`,
//! `clear_line_resources`, `remove_line`, `read_path_status` and `info`.
//! Residency is observed through those accessors; this probe does not add or
//! fabricate product instrumentation.
mod scenarios;
use scenarios::run_scenarios;

use crate::resources::types::{
    Churn, Identity, Phase, Provenance, ScenarioRecord, ScenarioStep, SpecLine, SpecPath,
};
use crate::resources::{ProbeResult, ProbeSpec};
use matplotlib_gx_core::{
    model::{
        Line2D, LineData, LineId, LineStyle, LineUpdate, Path2D, PathCommand, PathData, PathId,
        PathUpdate,
    },
    render::{
        Antialiasing, CurveRenderRequest, OffscreenRenderer, RendererConfig,
        primitives::stroke::{
            CurveLimits, CurveTolerance, LineAppearance, LineCap, LineDash, LineJoin,
            LineRenderRequest, LineView,
        },
    },
};
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs,
    io::Write,
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const DRAW_TIMEOUT: Duration = Duration::from_secs(30);

/// Identities captured by the harness before execution.
pub struct Identities {
    /// Frozen acceptance standard hash.
    pub standard_sha256: String,
    /// Source inventory hash resolved before execution.
    pub source_sha256: String,
    /// Standalone probe lockfile hash.
    pub lock_sha256: String,
}

fn sha256_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn now_unix() -> Result<u64, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn program_sha256() -> Result<String, Box<dyn Error>> {
    Ok(sha256_bytes(&fs::read(std::env::current_exe()?)?))
}

fn parse_cap(value: &str) -> Result<LineCap, Box<dyn Error>> {
    match value {
        "butt" => Ok(LineCap::Butt),
        "square" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(format!("unknown cap: {other}").into()),
    }
}

fn parse_join(value: &str) -> Result<LineJoin, Box<dyn Error>> {
    match value {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(format!("unknown join: {other}").into()),
    }
}

fn style(width_points: f64) -> LineStyle {
    LineStyle {
        color: [0.0, 0.0, 0.0, 1.0],
        width_points,
        visible: true,
    }
}

fn build_path_data(spec: &SpecPath) -> Result<PathData, Box<dyn Error>> {
    let mut commands = Vec::with_capacity(spec.commands.len());
    for command in &spec.commands {
        let point = |index: usize| -> Result<[f64; 2], Box<dyn Error>> {
            command
                .points
                .get(index)
                .copied()
                .ok_or_else(|| format!("command {} needs point {index}", command.code).into())
        };
        commands.push(match command.code.as_str() {
            "move" => PathCommand::MoveTo(point(0)?),
            "line" => PathCommand::LineTo(point(0)?),
            "curve" => PathCommand::CubicTo {
                control1: point(0)?,
                control2: point(1)?,
                to: point(2)?,
            },
            "close" => PathCommand::ClosePath,
            other => return Err(format!("unknown command: {other}").into()),
        });
    }
    Ok(PathData::new(commands)?)
}

fn build_paths(specs: &[SpecPath], width_points: f64) -> Result<Vec<Path2D>, Box<dyn Error>> {
    let mut paths = Vec::with_capacity(specs.len());
    for spec in specs {
        paths.push(Path2D::new(
            PathId::new(spec.id),
            build_path_data(spec)?,
            style(width_points),
        )?);
    }
    Ok(paths)
}

fn build_line(spec: &SpecLine, width_points: f64) -> Result<Line2D, Box<dyn Error>> {
    Ok(Line2D::new(
        LineId::new(spec.id),
        LineData::from_points(spec.points.clone()),
        style(width_points),
    )?)
}

fn build_lines(specs: &[SpecLine], width_points: f64) -> Result<Vec<Line2D>, Box<dyn Error>> {
    let mut lines = Vec::with_capacity(specs.len());
    for spec in specs {
        lines.push(build_line(spec, width_points)?);
    }
    Ok(lines)
}

fn dash_for(spec: &SpecLine) -> Result<Option<LineDash>, Box<dyn Error>> {
    match &spec.dash {
        Some(dash) => Ok(Some(LineDash::new(
            &dash.pattern,
            dash.offset,
            parse_cap(&dash.cap)?,
            parse_join(&dash.join)?,
            dash.miter_limit,
        )?)),
        None => Ok(None),
    }
}

fn line_requests<'a>(
    lines: &'a [Line2D],
    specs: &'a [SpecLine],
    view: LineView,
    appearance: LineAppearance,
) -> Result<Vec<LineRenderRequest<'a>>, Box<dyn Error>> {
    let mut requests = Vec::with_capacity(lines.len());
    for (line, spec) in lines.iter().zip(specs) {
        requests.push(LineRenderRequest {
            line,
            view,
            appearance,
            dash: dash_for(spec)?,
        });
    }
    Ok(requests)
}

fn path_requests<'a>(
    paths: &'a [Path2D],
    specs: &'a [SpecPath],
    view: LineView,
    appearance: LineAppearance,
) -> Result<Vec<CurveRenderRequest<'a>>, Box<dyn Error>> {
    let mut requests = Vec::with_capacity(paths.len());
    for (path, spec) in paths.iter().zip(specs) {
        requests.push(CurveRenderRequest {
            path,
            view,
            appearance,
            tolerance: CurveTolerance::new(spec.tolerance_px)?,
            limits: CurveLimits::default(),
            dash: None,
        });
    }
    Ok(requests)
}

fn draw_all(
    renderer: &mut OffscreenRenderer,
    lines: &[Line2D],
    line_specs: &[SpecLine],
    paths: &[Path2D],
    path_specs: &[SpecPath],
    view: LineView,
    appearance: LineAppearance,
) -> Result<(), Box<dyn Error>> {
    let lines = line_requests(lines, line_specs, view, appearance)?;
    let paths = path_requests(paths, path_specs, view, appearance)?;
    renderer.draw_frame_with_paths(&lines, &paths)?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    Ok(())
}

fn draw_line(
    renderer: &mut OffscreenRenderer,
    line: &Line2D,
    view: LineView,
    appearance: LineAppearance,
    dash: Option<LineDash>,
) -> Result<(), Box<dyn Error>> {
    renderer.draw_line(LineRenderRequest {
        line,
        view,
        appearance,
        dash,
    })?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    Ok(())
}

fn draw_path(
    renderer: &mut OffscreenRenderer,
    path: &Path2D,
    spec: &SpecPath,
    view: LineView,
    appearance: LineAppearance,
) -> Result<(), Box<dyn Error>> {
    renderer.draw_path(CurveRenderRequest {
        path,
        view,
        appearance,
        tolerance: CurveTolerance::new(spec.tolerance_px)?,
        limits: CurveLimits::default(),
        dash: None,
    })?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    Ok(())
}

fn resident_paths(renderer: &OffscreenRenderer, paths: &[Path2D]) -> Result<u32, Box<dyn Error>> {
    let mut count = 0_u32;
    for path in paths {
        if let Some(status) = renderer.read_path_status(path.id())? {
            if status.bits != 0 || status.points < 2 {
                return Err(format!("path {:?} failed expansion: {status:?}", path.id()).into());
            }
            count += 1;
        }
    }
    Ok(count)
}

fn counters(
    renderer: &OffscreenRenderer,
    id: &str,
    paths: &[Path2D],
) -> Result<Phase, Box<dyn Error>> {
    let stats = renderer.last_line_stats().unwrap_or_default();
    let encoded = renderer
        .last_frame_stats()
        .ok_or("missing encoded frame statistics")?;
    Ok(Phase {
        id: id.into(),
        resident_paths: resident_paths(renderer, paths)?,
        resident_lines: u32::try_from(renderer.resident_line_count())?,
        buffer_creations: stats.buffer_creations,
        draw_calls: u32::try_from(encoded.encoded.draws_emitted)?,
        line_count: stats.line_count,
        point_count: stats.point_count,
        data_point_scans: stats.data_point_scans,
        dash_line_count: stats.dash_line_count,
        dash_vertex_bound: stats.dash_vertex_bound,
        dash_upload_bytes: stats.dash_upload_bytes,
        dash_scan_points: stats.dash_scan_points,
        dash_tessellations: stats.dash_tessellations,
        curve_count: stats.curve_count,
        curve_command_count: stats.curve_command_count,
        curve_point_capacity: stats.curve_point_capacity,
        curve_run_count: stats.curve_run_count,
        curve_command_upload_bytes: stats.curve_command_upload_bytes,
        curve_bound_upload_bytes: stats.curve_bound_upload_bytes,
        curve_cap_upload_bytes: stats.curve_cap_upload_bytes,
        curve_expansions: stats.curve_expansions,
        curve_scanned_commands: stats.curve_scanned_commands,
        point_upload_bytes: stats.point_upload_bytes,
        run_id_upload_bytes: stats.run_id_upload_bytes,
        uniform_upload_bytes: stats.uniform_upload_bytes,
    })
}

fn step_from_phase(action: &str, phase: &Phase) -> ScenarioStep {
    ScenarioStep {
        action: action.into(),
        resident: phase.resident_paths.saturating_add(phase.resident_lines),
        buffer_creations: phase.buffer_creations,
        draw_calls: phase.draw_calls,
        point_upload_bytes: phase.point_upload_bytes,
        data_point_scans: phase.data_point_scans,
        curve_expansions: phase.curve_expansions,
        dash_tessellations: phase.dash_tessellations,
        dash_upload_bytes: phase.dash_upload_bytes,
        rss_bytes: None,
    }
}

fn manual_step(action: &str, resident: u32, rss_bytes: Option<u64>) -> ScenarioStep {
    ScenarioStep {
        action: action.into(),
        resident,
        buffer_creations: 0,
        draw_calls: 0,
        point_upload_bytes: 0,
        data_point_scans: 0,
        curve_expansions: 0,
        dash_tessellations: 0,
        dash_upload_bytes: 0,
        rss_bytes,
    }
}

// A lifecycle action emits no draw, but its remaining residency must come
// from the renderer rather than the expected answer in the gate.
fn idle_step(action: &str, renderer: &OffscreenRenderer) -> Result<ScenarioStep, Box<dyn Error>> {
    let resident = renderer
        .resident_line_count()
        .checked_add(renderer.resident_path_count())
        .ok_or("resident object count overflow")?;
    Ok(manual_step(action, u32::try_from(resident)?, None))
}

fn zigzag(count: usize, low: f64, high: f64) -> Vec<[f64; 2]> {
    let span = (count.saturating_sub(1)).max(1) as f64;
    (0..count)
        .map(|index| {
            let t = index as f64 / span;
            let y = if index % 2 == 0 { low } else { high };
            [low + t * (high - low), y]
        })
        .collect()
}

fn new_renderer(options: RendererConfig) -> Result<OffscreenRenderer, Box<dyn Error>> {
    Ok(OffscreenRenderer::new(options)?)
}

fn powershell(query: &str) -> Result<u64, Box<dyn Error>> {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", query])
        .output()?;
    if !output.status.success() {
        return Err("process memory query failed".into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().parse()?)
}

fn working_set() -> Result<u64, Box<dyn Error>> {
    powershell(&format!(
        "(Get-Process -Id {}).WorkingSet64",
        std::process::id()
    ))
}

fn peak_rss() -> Result<u64, Box<dyn Error>> {
    powershell(&format!(
        "(Get-Process -Id {}).PeakWorkingSet64",
        std::process::id()
    ))
}

fn scenario(id: &str, object_count: u32, steps: Vec<ScenarioStep>) -> ScenarioRecord {
    ScenarioRecord {
        id: id.into(),
        object_count,
        steps,
    }
}

/// Execute the probe and write one new result file.
pub fn run(bytes: Vec<u8>, output: &str, identities: Identities) -> Result<(), Box<dyn Error>> {
    let spec: ProbeSpec = serde_json::from_slice(&bytes)?;
    if let Err(error) = crate::resources::validate_spec(&spec) {
        return Err(error.into());
    }
    if cfg!(debug_assertions) {
        return Err("resource probe must run as a release build".into());
    }
    let spec_sha256 = sha256_bytes(&bytes);
    let view = LineView::from_ranges(
        [spec.view[0], spec.view[1]],
        [spec.view[2], spec.view[3]],
        [f64::from(spec.width), f64::from(spec.height)],
        spec.dpi,
    )?;
    let appearance = LineAppearance {
        cap: parse_cap(&spec.cap)?,
        join: parse_join(&spec.join)?,
        miter_limit: 4.0,
    };
    appearance.validate()?;
    // Frozen resource invariants measure per-line allocation and growth.
    // Keep this explicit when product defaults evolve to shared arenas.
    let options = RendererConfig {
        storage: matplotlib_gx_core::render::StorageStrategy::PerLine,
        width: spec.width,
        height: spec.height,
        background_srgb8: [255; 4],
        antialiasing: Antialiasing::Msaa4,
            ..RendererConfig::default()
        };
    let mut paths = build_paths(&spec.paths, spec.width_points)?;
    let alt_paths = build_paths(&spec.paths_alt, spec.width_points)?;
    let mut lines = build_lines(&spec.lines, spec.width_points)?;
    let alt_lines = build_lines(&spec.lines_alt, spec.width_points)?;
    let path_ids: Vec<PathId> = paths.iter().map(Path2D::id).collect();
    let line_ids: Vec<LineId> = lines.iter().map(Line2D::id).collect();
    let mut renderer = new_renderer(options)?;

    draw_all(
        &mut renderer,
        &lines,
        &spec.lines,
        &paths,
        &spec.paths,
        view,
        appearance,
    )?;
    let cold = counters(&renderer, "cold", &paths)?;
    draw_all(
        &mut renderer,
        &lines,
        &spec.lines,
        &paths,
        &spec.paths,
        view,
        appearance,
    )?;
    let steady = counters(&renderer, "steady_redraw", &paths)?;

    for (line, target) in lines.iter_mut().zip(&alt_lines) {
        line.commit(
            LineUpdate::new(line.revisions().commit)
                .with_data(LineData::from_points(target.data().points().to_vec())),
        )?;
    }
    for (path, target) in paths.iter_mut().zip(&alt_paths) {
        path.commit(PathUpdate::new(path.revisions().commit).with_data(target.data().clone()))?;
    }
    draw_all(
        &mut renderer,
        &lines,
        &spec.lines,
        &paths,
        &spec.paths,
        view,
        appearance,
    )?;
    let update = counters(&renderer, "update", &paths)?;

    renderer.clear_line_resources();
    let mut release = Vec::with_capacity(path_ids.len() + line_ids.len());
    for id in &path_ids {
        release.push(
            renderer
                .read_path_status(*id)?
                .map(|status| format!("{}/{}", status.bits, status.points)),
        );
    }
    for _ in &line_ids {
        release.push((renderer.resident_line_count() > 0).then(|| "line-resident".to_string()));
    }
    renderer.draw_frame_with_paths(&[], &[])?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    let empty = counters(&renderer, "empty_after_release", &paths)?;

    draw_all(
        &mut renderer,
        &lines,
        &spec.lines,
        &paths,
        &spec.paths,
        view,
        appearance,
    )?;
    let rebuild = counters(&renderer, "rebuild_after_release", &paths)?;

    let mut creations = Vec::with_capacity(spec.rounds as usize);
    let mut resident_after_clear = Vec::with_capacity(spec.rounds as usize);
    // The rebuild phase left resident allocations. Every churn round must start
    // cold, including the first one.
    renderer.clear_line_resources();
    // Measure churn after warm-up/rebuild so cold-start caches do not become
    // churn growth.
    let working_set_before = working_set()?;
    for _ in 0..spec.rounds {
        draw_all(
            &mut renderer,
            &lines,
            &spec.lines,
            &paths,
            &spec.paths,
            view,
            appearance,
        )?;
        let phase = counters(&renderer, "churn", &paths)?;
        creations.push(u64::from(phase.buffer_creations));
        renderer.clear_line_resources();
        resident_after_clear.push(u64::try_from(
            renderer.resident_line_count() + resident_paths(&renderer, &paths)? as usize,
        )?);
    }
    renderer.draw_frame_with_paths(&[], &[])?;
    renderer.wait_for_last_draw(DRAW_TIMEOUT)?;
    let working_set_after = working_set()?;
    let info = renderer.info();

    let (scenarios, mut notes) = if spec.schema_version == 2 {
        run_scenarios(&spec, view, appearance, options)?
    } else {
        (
            Vec::new(),
            vec![
                "Schema 1 probe covers closed paths only; expanded coverage is not recorded."
                    .into(),
            ],
        )
    };
    notes.push("This is a resource probe, not a no-readback performance endpoint.".into());
    let result = ProbeResult {
        schema_version: spec.schema_version,
        spec_sha256: spec_sha256.clone(),
        identity: Identity {
            adapter: info.adapter.clone(),
            backend: info.backend.clone(),
            device_type: info.device_type.clone(),
            driver: info.driver.clone(),
            format: info.format.clone(),
            sample_count: info.sample_count,
            release: true,
        },
        path_count: u32::try_from(spec.paths.len() + spec.lines.len())?,
        rounds: spec.rounds,
        phases: vec![cold, steady, update, empty, rebuild],
        release,
        churn: Churn {
            creations_per_round: creations,
            resident_after_clear,
            working_set_before_bytes: working_set_before,
            working_set_after_bytes: working_set_after,
            working_set_growth_bytes: working_set_after.saturating_sub(working_set_before),
            peak_rss_bytes: peak_rss()?,
        },
        provenance: Some(Provenance {
            standard_sha256: identities.standard_sha256,
            source_sha256: identities.source_sha256,
            spec_sha256,
            lock_sha256: identities.lock_sha256,
            program_sha256: program_sha256()?,
            produced_unix_seconds: now_unix()?,
        }),
        scenarios,
        notes,
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    file.write_all(&serde_json::to_vec_pretty(&result)?)?;
    Ok(())
}
