//! Real GX candidate entry: neutral scene -> ordered clipped frame -> PNG.
//!
//! The driver builds the same slot metadata the product validates, checks the
//! resolved order and scissor against the scene file *before* drawing, then
//! calls [`OffscreenRenderer::draw_frame_ordered`] and reads the target back.
//! A pre-check mismatch aborts the run instead of writing an image.

use std::collections::HashMap;
use std::path::Path;

use matplotlib_gx_core::draw::clip::{ClipOutcome, ClipTarget};
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget, plan_frame};
use matplotlib_gx_core::model::{
    Line2D, LineData, LineId, LineStyle, Path2D, PathCommand, PathData, PathId,
};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineDash, LineDrawStats,
    LineRenderRequest, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig, RendererInfo};
use serde_json::json;

use crate::scene::{
    Artist, FrameBlock, FrameSpec, Result, Scene, error, parse_cap, parse_color, parse_join,
};
use crate::util;

/// One prepared Artist before the product owns it.
struct ArtistPlan {
    appearance: LineAppearance,
    dash: Option<LineDash>,
}

/// Render every frame of one image scene and return its run record.
///
/// # Errors
///
/// Returns an error for an unsupported frame description, a rejected model or
/// frame input, a pre-check mismatch against the scene file, a GPU failure, or
/// an existing output file.
pub(crate) fn render_scene(
    scene: &Scene,
    run: &Path,
    source_commit: &str,
    input_sha256: &str,
) -> Result<serde_json::Value> {
    if !scene.image {
        return Err(error(format!("{} is not an image scene", scene.name)));
    }
    if scene.frames.is_empty() {
        return Err(error(format!("{} has no frames", scene.name)));
    }
    if !crate::scene::safe_id(&scene.name) {
        return Err(error(format!("unsafe scene name {}", scene.name)));
    }
    let frame_spec = &scene.frame;
    let antialiasing = match frame_spec.sample_count {
        1 => Antialiasing::None,
        4 => Antialiasing::Msaa4,
        other => return Err(error(format!("unsupported sample count {other}"))),
    };
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: frame_spec.width,
        height: frame_spec.height,
        background_srgb8: frame_spec.background_srgb8()?,
        antialiasing,
        ..RendererConfig::default()
    })?;
    let identity = renderer_json(renderer.info());

    let mut frames = Vec::with_capacity(scene.frames.len());
    for block in &scene.frames {
        frames.push(render_frame(
            scene,
            block,
            &mut renderer,
            run,
            source_commit,
            input_sha256,
            &identity,
        )?);
    }

    Ok(json!({
        "scene": scene.name,
        "requirement": scene.requirement,
        "purpose": scene.purpose,
        "frame": frame_json(frame_spec),
        "renderer": identity,
        "frames": frames,
    }))
}

/// Render one frame of a scene.
fn render_frame(
    scene: &Scene,
    block: &FrameBlock,
    renderer: &mut OffscreenRenderer,
    run: &Path,
    source_commit: &str,
    input_sha256: &str,
    identity: &serde_json::Value,
) -> Result<serde_json::Value> {
    let frame_spec = &scene.frame;
    let label = format!("{}/frame-{}", scene.name, block.index);
    if block.artists.is_empty() {
        return Err(error(format!("{label} has no artists")));
    }

    let mut lines: Vec<Line2D> = Vec::new();
    let mut paths: Vec<Path2D> = Vec::new();
    let mut line_plans: Vec<ArtistPlan> = Vec::new();
    let mut path_plans: Vec<ArtistPlan> = Vec::new();
    let mut slots: Vec<FrameSlot> = Vec::with_capacity(block.artists.len());
    let mut visible: HashMap<u32, bool> = HashMap::with_capacity(block.artists.len());
    let mut kinds: HashMap<u32, String> = HashMap::with_capacity(block.artists.len());

    for artist in &block.artists {
        let style = line_style(artist)?;
        let appearance = LineAppearance {
            cap: parse_cap(&artist.style.solid_capstyle)?,
            join: parse_join(&artist.style.solid_joinstyle)?,
            miter_limit: artist.style.miter_limit,
        };
        let dash = match artist.style.dash.as_ref() {
            Some(dash) => Some(LineDash::new(
                &dash.pattern,
                dash.offset_points,
                parse_cap(&dash.cap)?,
                parse_join(&dash.join)?,
                dash.miter_limit,
            )?),
            None => None,
        };
        if artist.kind == "path" && dash.is_some() {
            return Err(error(format!(
                "{label}/slot-{}: dashes are rejected for curve paths",
                artist.slot
            )));
        }
        let clip = match artist.clip {
            Some(rect) => Some(rect.to_clip_rect()?),
            None => None,
        };
        let id_base = u64::from(block.index + 1) * 100_000;
        let target = match artist.kind.as_str() {
            "line" => {
                if artist.points.len() < 2 {
                    return Err(error(format!(
                        "{label}/slot-{}: a line needs at least two points",
                        artist.slot
                    )));
                }
                let line = Line2D::new(
                    LineId::new(id_base + u64::from(artist.slot)),
                    LineData::from_points(artist.points.clone()),
                    style,
                )?;
                lines.push(line);
                line_plans.push(ArtistPlan { appearance, dash });
                FrameTarget::Line(index_u32(lines.len() - 1, &label)?)
            }
            "path" => {
                let commands = build_commands(artist, &label)?;
                let path = Path2D::new(
                    PathId::new(id_base + u64::from(artist.slot)),
                    PathData::new(commands)?,
                    style,
                )?;
                paths.push(path);
                path_plans.push(ArtistPlan { appearance, dash });
                FrameTarget::Path(index_u32(paths.len() - 1, &label)?)
            }
            other => {
                return Err(error(format!(
                    "{label}/slot-{}: unknown kind {other}",
                    artist.slot
                )));
            }
        };
        slots.push(FrameSlot {
            slot: artist.slot,
            target,
            zorder: artist.zorder,
            insertion_index: artist.insertion_index,
            clip,
        });
        visible.insert(artist.slot, artist.visible);
        kinds.insert(artist.slot, artist.kind.clone());
    }

    let target = ClipTarget::new(frame_spec.width, frame_spec.height)?;
    let plan = plan_frame(target, lines.len(), paths.len(), &slots)?;
    let order: Vec<u32> = plan.ordered_slots().to_vec();
    let clips = plan.clips();

    let mut rows = Vec::with_capacity(order.len());
    let mut draw_slots = 0usize;
    for (index, ordered_slot) in order.iter().enumerate() {
        let slot = clips
            .slot(index)
            .ok_or_else(|| error(format!("{label}: clip plan lost slot {index}")))?;
        if slot != *ordered_slot {
            return Err(error(format!(
                "{label}: clip slot {slot} at index {index} differs from ordered slot {ordered_slot}"
            )));
        }
        // Exercise the exact call the encoder makes for every sub-pass.
        let _action = clips.action_for_slot(index, slot, target)?;
        let outcome = clips
            .outcome(index)
            .ok_or_else(|| error(format!("{label}: clip plan has no outcome at {index}")))?;
        let visible_here = visible.get(&slot).copied().unwrap_or(false);
        if visible_here && !outcome.is_empty() {
            draw_slots += 1;
        }
        rows.push(json!({
            "draw_index": index,
            "slot": slot,
            "kind": kinds.get(&slot).cloned().unwrap_or_default(),
            "visible": visible_here,
            "outcome": outcome_name(outcome),
            "scissor": outcome_scissor(outcome, target),
        }));
    }

    precheck(scene, block, &label, &order, &rows, draw_slots)?;
    let rois = roi_records(block, frame_spec, &label)?;
    let controls = control_records(block, &label)?;

    let view = LineView::from_ranges(
        [0.0, f64::from(frame_spec.width)],
        [0.0, f64::from(frame_spec.height)],
        [f64::from(frame_spec.width), f64::from(frame_spec.height)],
        frame_spec.dpi,
    )?;
    let line_requests: Vec<LineRenderRequest<'_>> = lines
        .iter()
        .zip(&line_plans)
        .map(|(line, artist)| LineRenderRequest {
            line,
            view,
            appearance: artist.appearance,
            dash: artist.dash,
        })
        .collect();
    let path_requests: Vec<CurveRenderRequest<'_>> = paths
        .iter()
        .zip(&path_plans)
        .map(|(path, artist)| CurveRenderRequest {
            path,
            view,
            appearance: artist.appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })
        .collect();

    renderer.draw_frame_ordered(&line_requests, &path_requests, &slots)?;
    let stats = renderer
        .last_line_stats()
        .ok_or_else(|| error(format!("{label}: no line stats after draw")))?;
    let image = renderer.readback()?;
    if image.width != frame_spec.width || image.height != frame_spec.height {
        return Err(error(format!(
            "{label}: readback is {}x{}, target is {}x{}",
            image.width, image.height, frame_spec.width, frame_spec.height
        )));
    }
    let png = util::encode_png(image.rgba, frame_spec.width, frame_spec.height)?;
    let directory = run
        .join("candidate")
        .join(&scene.name)
        .join(format!("frame-{}", block.index));
    util::write_new(&directory.join("candidate.png"), &png)?;

    let relative = format!(
        "candidate/{}/frame-{}/candidate.png",
        scene.name, block.index
    );
    let record = json!({
        "scene": scene.name,
        "frame": block.index,
        "label": block.label,
        "candidate": relative,
        "candidate_sha256": util::sha256(&png),
        "candidate_bytes": png.len(),
        "width": frame_spec.width,
        "height": frame_spec.height,
        "dpi": frame_spec.dpi,
        "source_commit": source_commit,
        "input_sha256": input_sha256,
        "renderer": identity,
        "order": order,
        "actions": rows,
        "draw_slots": draw_slots,
        "stats": stats_json(stats),
        "rois": rois,
        "negative_controls": controls,
        "precheck": {
            "order_matches_declared": true,
            "actions_match_declared": true,
            "draw_count_matches_declared": true,
        },
    });
    util::write_json(&directory.join("gx-render.json"), &record)?;
    Ok(record)
}

/// Compare the resolved plan with the scene file before any pixel is written.
fn precheck(
    scene: &Scene,
    block: &FrameBlock,
    label: &str,
    order: &[u32],
    rows: &[serde_json::Value],
    draw_slots: usize,
) -> Result<()> {
    let expected = &block.expected;
    if !expected.order.is_empty() && expected.order.as_slice() != order {
        return Err(error(format!(
            "{label}: resolved order {order:?} differs from declared {:?}",
            expected.order
        )));
    }
    if !expected.actions.is_empty() {
        if expected.actions.len() != rows.len() {
            return Err(error(format!(
                "{label}: declared {} action rows, resolved {}",
                expected.actions.len(),
                rows.len()
            )));
        }
        for (declared, resolved) in expected.actions.iter().zip(rows) {
            let slot = resolved["slot"].as_u64().unwrap_or(u64::MAX) as u32;
            if declared.slot != slot {
                return Err(error(format!(
                    "{label}: action row slot {slot} differs from declared {}",
                    declared.slot
                )));
            }
            let outcome = resolved["outcome"].as_str().unwrap_or_default();
            if declared.outcome != outcome {
                return Err(error(format!(
                    "{label}/slot-{slot}: resolved outcome {outcome} differs from declared {}",
                    declared.outcome
                )));
            }
            if let Some(declared_scissor) = declared.scissor {
                let resolved_scissor = resolved["scissor"]
                    .as_array()
                    .map(|values| {
                        values
                            .iter()
                            .map(|value| value.as_u64().unwrap_or(u64::MAX) as u32)
                            .collect::<Vec<u32>>()
                    })
                    .unwrap_or_default();
                if resolved_scissor.as_slice() != declared_scissor.as_slice() {
                    return Err(error(format!(
                        "{label}/slot-{slot}: resolved scissor {resolved_scissor:?} differs from declared {declared_scissor:?}"
                    )));
                }
            }
        }
    }
    if let Some(declared) = expected.draw_count
        && declared != draw_slots
    {
        return Err(error(format!(
            "{label}: resolved {draw_slots} drawable slots, declared {declared}"
        )));
    }
    if scene.frame.width == 0 || scene.frame.height == 0 {
        return Err(error(format!("{label}: zero-sized target")));
    }
    Ok(())
}

/// Validate and record the declared ROIs so the comparison entry has one
/// machine-readable list bound to the same run.
fn roi_records(
    block: &FrameBlock,
    frame: &FrameSpec,
    label: &str,
) -> Result<Vec<serde_json::Value>> {
    let mut seen = std::collections::HashSet::new();
    let mut records = Vec::with_capacity(block.rois.len());
    for roi in &block.rois {
        let [left, top, right, bottom] = roi.bounds;
        if left >= right || top >= bottom {
            return Err(error(format!(
                "{label}/roi-{}: bounds {:?} are empty or reversed",
                roi.name, roi.bounds
            )));
        }
        if right > frame.width || bottom > frame.height {
            return Err(error(format!(
                "{label}/roi-{}: bounds {:?} exceed {}x{}",
                roi.name, roi.bounds, frame.width, frame.height
            )));
        }
        if !seen.insert(roi.name.as_str()) {
            return Err(error(format!("{label}: duplicate roi name {}", roi.name)));
        }
        records.push(json!({
            "name": roi.name,
            "bounds": roi.bounds,
            "expect": roi.expect,
        }));
    }
    Ok(records)
}

/// Validate and record the declared negative controls.
fn control_records(block: &FrameBlock, label: &str) -> Result<Vec<serde_json::Value>> {
    let roi_names: Vec<&str> = block.rois.iter().map(|roi| roi.name.as_str()).collect();
    let mut records = Vec::with_capacity(block.negative_controls.len());
    for control in &block.negative_controls {
        if control.frame != block.index {
            return Err(error(format!(
                "{label}/control-{}: targets frame {}, not this frame",
                control.name, control.frame
            )));
        }
        if !roi_names.contains(&control.must_differ_in.as_str()) {
            return Err(error(format!(
                "{label}/control-{}: must_differ_in {} is not a declared roi",
                control.name, control.must_differ_in
            )));
        }
        if control.min_changed_pixels == 0 {
            return Err(error(format!(
                "{label}/control-{}: min_changed_pixels must be at least 1",
                control.name
            )));
        }
        records.push(json!({
            "name": control.name,
            "kind": control.kind,
            "must_differ_in": control.must_differ_in,
            "min_changed_pixels": control.min_changed_pixels,
            "why": control.why,
        }));
    }
    Ok(records)
}

fn line_style(artist: &Artist) -> Result<LineStyle> {
    Ok(LineStyle {
        color: parse_color(&artist.style.color)?,
        width_points: artist.style.linewidth_pt,
        visible: artist.visible,
    })
}

fn build_commands(artist: &Artist, label: &str) -> Result<Vec<PathCommand>> {
    let mut commands = Vec::with_capacity(artist.commands.len());
    for command in &artist.commands {
        let point = |index: usize| -> Result<[f64; 2]> {
            command.points.get(index).copied().ok_or_else(|| {
                error(format!(
                    "{label}/slot-{}: command {} is missing point {index}",
                    artist.slot, command.code
                ))
            })
        };
        commands.push(match command.code.as_str() {
            "move" => PathCommand::MoveTo(point(0)?),
            "line" => PathCommand::LineTo(point(0)?),
            "quad" => PathCommand::QuadTo {
                control: point(0)?,
                to: point(1)?,
            },
            "cubic" => PathCommand::CubicTo {
                control1: point(0)?,
                control2: point(1)?,
                to: point(2)?,
            },
            "close" => PathCommand::ClosePath,
            other => return Err(error(format!("{label}: unknown command {other}"))),
        });
    }
    Ok(commands)
}

fn index_u32(value: usize, label: &str) -> Result<u32> {
    u32::try_from(value).map_err(|_| error(format!("{label}: request index overflow")))
}

fn outcome_name(outcome: ClipOutcome) -> &'static str {
    match outcome {
        ClipOutcome::Unclipped => "unclipped",
        ClipOutcome::Empty => "empty",
        ClipOutcome::Scissor(_) => "scissor",
    }
}

fn outcome_scissor(outcome: ClipOutcome, target: ClipTarget) -> Option<[u32; 4]> {
    match outcome {
        ClipOutcome::Unclipped => Some([0, 0, target.width(), target.height()]),
        ClipOutcome::Empty => None,
        ClipOutcome::Scissor(rect) => {
            let (x, y, width, height) = rect.as_wgpu_tuple();
            Some([x, y, width, height])
        }
    }
}

/// Renderer identity as recorded in every frame.
pub(crate) fn renderer_json(info: &RendererInfo) -> serde_json::Value {
    json!({
        "adapter": info.adapter.clone(),
        "backend": info.backend.clone(),
        "device_type": info.device_type.clone(),
        "driver": info.driver.clone(),
        "driver_info": info.driver_info.clone(),
        "format": info.format.clone(),
        "sample_count": info.sample_count,
        "antialiasing": info.antialiasing.clone(),
        "mapping": info.mapping.clone(),
    })
}

/// Fixed target description as recorded in every frame.
pub(crate) fn frame_json(spec: &FrameSpec) -> serde_json::Value {
    json!({
        "width": spec.width,
        "height": spec.height,
        "dpi": spec.dpi,
        "sample_count": spec.sample_count,
        "background": spec.background.clone(),
    })
}

/// Prepare statistics as recorded in every frame.
pub(crate) fn stats_json(stats: LineDrawStats) -> serde_json::Value {
    json!({
        "line_count": stats.line_count,
        "point_count": stats.point_count,
        "segment_vertex_count": stats.segment_vertex_count,
        "join_vertex_count": stats.join_vertex_count,
        "disc_vertex_count": stats.disc_vertex_count,
        "disc_draw_calls": stats.disc_draw_calls,
        "draw_calls": stats.draw_calls,
        "point_upload_bytes": stats.point_upload_bytes,
        "run_id_upload_bytes": stats.run_id_upload_bytes,
        "uniform_upload_bytes": stats.uniform_upload_bytes,
        "buffer_creations": stats.buffer_creations,
        "data_point_scans": stats.data_point_scans,
        "dash_line_count": stats.dash_line_count,
        "dash_vertex_bound": stats.dash_vertex_bound,
        "dash_upload_bytes": stats.dash_upload_bytes,
        "dash_scan_points": stats.dash_scan_points,
        "dash_tessellations": stats.dash_tessellations,
        "curve_count": stats.curve_count,
        "curve_command_count": stats.curve_command_count,
        "curve_point_capacity": stats.curve_point_capacity,
        "curve_run_count": stats.curve_run_count,
        "curve_command_upload_bytes": stats.curve_command_upload_bytes,
        "curve_bound_upload_bytes": stats.curve_bound_upload_bytes,
        "curve_cap_upload_bytes": stats.curve_cap_upload_bytes,
        "curve_expansions": stats.curve_expansions,
        "curve_scanned_commands": stats.curve_scanned_commands,
    })
}
