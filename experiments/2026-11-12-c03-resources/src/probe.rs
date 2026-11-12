//! GPU probe for the resource-lifecycle runner.
//!
//! Uses only APIs that are public today: `draw_paths`, `wait_for_last_draw`,
//! `last_line_stats`, `clear_line_resources`, `read_path_status` and `info`.
//! Residency is observed through `read_path_status` returning `None` after a
//! release, so this probe needs no new product accessor.
use crate::resources::types::{Phase, SpecCommand, SpecPath};
use crate::resources::{ProbeResult, ProbeSpec};
use matplotlib_gx_core::{
    model::{LineStyle, Path2D, PathCommand, PathData, PathId, PathUpdate},
    render::{
        Antialiasing, CurveRenderRequest, OffscreenRenderer, RenderOptions,
        line::{CurveLimits, CurveTolerance, LineAppearance, LineCap, LineJoin, LineView},
    },
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{error::Error, fs, io::Write, process::Command, time::Duration};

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

fn build(specs: &[SpecPath], width_points: f64) -> Result<Vec<Path2D>, Box<dyn Error>> {
    let mut paths = Vec::with_capacity(specs.len());
    for spec in specs {
        let mut commands = Vec::with_capacity(spec.commands.len());
        for SpecCommand { code, points } in &spec.commands {
            let point = |index: usize| -> Result<[f64; 2], Box<dyn Error>> {
                points
                    .get(index)
                    .copied()
                    .ok_or_else(|| format!("command {code} needs point {index}").into())
            };
            commands.push(match code.as_str() {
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
        paths.push(Path2D::new(
            PathId::new(spec.id),
            PathData::new(commands)?,
            LineStyle {
                color: [0.0, 0.0, 0.0, 1.0],
                width_points,
                visible: true,
            },
        )?);
    }
    Ok(paths)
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

struct Driver<'a> {
    view: LineView,
    appearance: LineAppearance,
    specs: &'a [SpecPath],
}

impl Driver<'_> {
    fn draw(
        &self,
        renderer: &mut OffscreenRenderer,
        paths: &[Path2D],
        id: &str,
    ) -> Result<Phase, Box<dyn Error>> {
        let requests = paths
            .iter()
            .zip(self.specs)
            .map(|(path, spec)| {
                Ok(CurveRenderRequest {
                    path,
                    view: self.view,
                    appearance: self.appearance,
                    tolerance: CurveTolerance::new(spec.tolerance_px)?,
                    limits: CurveLimits::default(),
                    dash: None,
                })
            })
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        renderer.draw_paths(&requests)?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        for path in paths {
            let status = renderer
                .read_path_status(path.id())?
                .ok_or("missing active path status")?;
            if !status.is_clean() || status.points < 2 {
                return Err(format!(
                    "resource probe path {:?} produced invalid expansion: {:?}",
                    path.id(),
                    status
                )
                .into());
            }
        }
        Ok(counters(renderer, id))
    }

    fn resident(
        &self,
        renderer: &OffscreenRenderer,
        ids: &[PathId],
    ) -> Result<u32, Box<dyn Error>> {
        let mut count = 0_u32;
        for id in ids {
            if renderer.read_path_status(*id)?.is_some() {
                count += 1;
            }
        }
        Ok(count)
    }
}

fn counters(renderer: &OffscreenRenderer, id: &str) -> Phase {
    let stats = renderer.last_line_stats().unwrap_or_default();
    Phase {
        id: id.into(),
        resident_paths: 0,
        buffer_creations: stats.buffer_creations,
        draw_calls: stats.draw_calls,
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
    }
}

pub fn run(bytes: Vec<u8>, output: &str) -> Result<(), Box<dyn Error>> {
    let spec: ProbeSpec = serde_json::from_slice(&bytes)?;
    if let Err(error) = crate::resources::validate_spec(&spec) {
        return Err(error.into());
    }
    if cfg!(debug_assertions) {
        return Err("resource probe must run as a release build".into());
    }
    let mut paths = build(&spec.paths, spec.width_points)?;
    let alt = build(&spec.paths_alt, spec.width_points)?;
    let ids: Vec<PathId> = paths.iter().map(Path2D::id).collect();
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
    let driver = Driver {
        view,
        appearance,
        specs: &spec.paths,
    };
    let mut renderer = OffscreenRenderer::new(RenderOptions {
        width: spec.width,
        height: spec.height,
        background_srgb8: [255; 4],
        antialiasing: Antialiasing::Msaa4,
    })?;
    let cold = driver.draw(&mut renderer, &paths, "cold")?;
    let cold = Phase {
        resident_paths: driver.resident(&renderer, &ids)?,
        ..cold
    };
    let steady = driver.draw(&mut renderer, &paths, "steady_redraw")?;
    let steady = Phase {
        resident_paths: driver.resident(&renderer, &ids)?,
        ..steady
    };

    for (path, target) in paths.iter_mut().zip(alt.iter()) {
        path.commit(PathUpdate::new(path.revisions().commit).with_data(target.data().clone()))?;
    }
    let update = driver.draw(&mut renderer, &paths, "update")?;
    let update = Phase {
        resident_paths: driver.resident(&renderer, &ids)?,
        ..update
    };

    renderer.clear_line_resources();
    let release: Vec<Option<String>> = ids
        .iter()
        .map(|id| -> Result<Option<String>, Box<dyn Error>> {
            Ok(renderer
                .read_path_status(*id)?
                .map(|status| format!("{}/{}", status.bits, status.points)))
        })
        .collect::<Result<_, _>>()?;
    renderer.draw_paths(&[])?;
    let empty = Phase {
        resident_paths: driver.resident(&renderer, &ids)?,
        ..counters(&renderer, "empty_after_release")
    };

    let rebuild = driver.draw(&mut renderer, &paths, "rebuild_after_release")?;
    let rebuild = Phase {
        resident_paths: driver.resident(&renderer, &ids)?,
        ..rebuild
    };

    let mut creations = Vec::with_capacity(spec.rounds as usize);
    let mut resident_after_clear = Vec::with_capacity(spec.rounds as usize);
    // The rebuild phase left resident allocations. Every churn round must
    // start cold, including the first one.
    renderer.clear_line_resources();
    // Measure churn after warm-up/rebuild, not before the first shader and
    // geometry allocation, so cold-start caches do not become churn growth.
    let working_set_before = working_set()?;
    for _ in 0..spec.rounds {
        let phase = driver.draw(&mut renderer, &paths, "churn")?;
        creations.push(u64::from(phase.buffer_creations));
        renderer.clear_line_resources();
        resident_after_clear.push(u64::from(driver.resident(&renderer, &ids)?));
    }
    renderer.draw_paths(&[])?;
    renderer.wait_for_last_draw(Duration::from_secs(30))?;
    let working_set_after = working_set()?;
    let info = renderer.info();
    let result = ProbeResult {
        schema_version: 1,
        spec_sha256: format!("{:x}", Sha256::digest(&bytes)),
        identity: crate::resources::types::Identity {
            adapter: info.adapter.clone(),
            backend: info.backend.clone(),
            device_type: info.device_type.clone(),
            driver: info.driver.clone(),
            format: info.format.clone(),
            sample_count: info.sample_count,
            release: true,
        },
        path_count: u32::try_from(spec.paths.len())?,
        rounds: spec.rounds,
        phases: vec![cold, steady, update, empty, rebuild],
        release,
        churn: crate::resources::types::Churn {
            creations_per_round: creations,
            resident_after_clear,
            working_set_before_bytes: working_set_before,
            working_set_after_bytes: working_set_after,
            working_set_growth_bytes: working_set_after.saturating_sub(working_set_before),
            peak_rss_bytes: peak_rss()?,
        },
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    let document = json!({
        "schema_version": result.schema_version,
        "spec_sha256": result.spec_sha256,
        "identity": {
            "adapter": result.identity.adapter,
            "backend": result.identity.backend,
            "device_type": result.identity.device_type,
            "driver": result.identity.driver,
            "format": result.identity.format,
            "sample_count": result.identity.sample_count,
            "release": result.identity.release
        },
        "path_count": result.path_count,
        "rounds": result.rounds,
        "phases": result.phases.iter().map(|phase| json!({
            "id": phase.id,
            "resident_paths": phase.resident_paths,
            "buffer_creations": phase.buffer_creations,
            "draw_calls": phase.draw_calls,
            "curve_count": phase.curve_count,
            "curve_command_count": phase.curve_command_count,
            "curve_point_capacity": phase.curve_point_capacity,
            "curve_run_count": phase.curve_run_count,
            "curve_command_upload_bytes": phase.curve_command_upload_bytes,
            "curve_bound_upload_bytes": phase.curve_bound_upload_bytes,
            "curve_cap_upload_bytes": phase.curve_cap_upload_bytes,
            "curve_expansions": phase.curve_expansions,
            "curve_scanned_commands": phase.curve_scanned_commands,
            "point_upload_bytes": phase.point_upload_bytes,
            "run_id_upload_bytes": phase.run_id_upload_bytes,
            "uniform_upload_bytes": phase.uniform_upload_bytes
        })).collect::<Vec<_>>(),
        "release": result.release,
        "churn": {
            "creations_per_round": result.churn.creations_per_round,
            "resident_after_clear": result.churn.resident_after_clear,
            "working_set_before_bytes": result.churn.working_set_before_bytes,
            "working_set_after_bytes": result.churn.working_set_after_bytes,
            "working_set_growth_bytes": result.churn.working_set_growth_bytes,
            "peak_rss_bytes": result.churn.peak_rss_bytes
        }
    });
    file.write_all(&serde_json::to_vec_pretty(&document)?)?;
    Ok(())
}
