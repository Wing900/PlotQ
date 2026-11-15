//! GPU curve path contracts. Compilation requires `--features gpu`.
//!
//! The CPU cases run everywhere. The device cases require `GX_GPU_TESTS=1`; the
//! curve acceptance profile sets that variable, and the receipt test prints
//! `gx-gpu-tests=on` so a run record can prove the device path executed. With
//! the variable set, a missing adapter fails the test instead of counting as a
//! pass; without it, the device cases print `gx-gpu-tests=off` and the
//! acceptance gate records NOT_RUN.

use std::time::Duration;

use matplotlib_gx_core::model::{
    LineStyle, Path2D, PathCommand, PathData, PathError, PathId, PathUpdate,
};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurvePreparer, CurveRenderRequest, CurveStatus, CurveTolerance, LineAppearance,
    LineCap, LineDrawStats, LineError, LineJoin, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn style() -> LineStyle {
    LineStyle {
        color: [0.0, 0.0, 0.0, 1.0],
        width_points: 3.0,
        visible: true,
    }
}

fn view() -> Result<LineView> {
    Ok(LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [640.0, 480.0],
        100.0,
    )?)
}

fn quad_path(id: u64) -> Result<Path2D> {
    Ok(Path2D::new(
        PathId::new(id),
        PathData::new(vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::QuadTo {
                control: [5.0, 9.0],
                to: [9.0, 1.0],
            },
        ])?,
        style(),
    )?)
}

fn cubic_path(id: u64) -> Result<Path2D> {
    Ok(Path2D::new(
        PathId::new(id),
        PathData::new(vec![
            PathCommand::MoveTo([1.0, 4.0]),
            PathCommand::CubicTo {
                control1: [3.0, 10.0],
                control2: [7.0, -2.0],
                to: [9.0, 4.0],
            },
        ])?,
        style(),
    )?)
}

fn path_from(id: u64, commands: Vec<PathCommand>) -> Result<Path2D> {
    Ok(Path2D::new(
        PathId::new(id),
        PathData::new(commands)?,
        style(),
    )?)
}

/// Wide stroke for seam probes: 40 pt at 100 dpi is 55.6 px, so a half width of
/// 27.8 px leaves room for a probe several pixels inside a join or cap.
fn thick_path(id: u64, commands: Vec<PathCommand>) -> Result<Path2D> {
    Ok(Path2D::new(
        PathId::new(id),
        PathData::new(commands)?,
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 40.0,
            visible: true,
        },
    )?)
}

fn curve_request(path: &Path2D) -> Result<CurveRenderRequest<'_>> {
    Ok(CurveRenderRequest {
        path,
        view: view()?,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    })
}

fn gpu_enabled() -> bool {
    std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1")
}

fn renderer() -> Result<OffscreenRenderer> {
    Ok(OffscreenRenderer::new(RendererConfig {
        width: 640,
        height: 480,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?)
}

/// Device receipt for the acceptance log.
///
/// A skipped device suite and an executed one produce identical `cargo test`
/// summaries, so the run record needs an explicit marker. The acceptance tool
/// requires `gx-gpu-tests=on` in this target's log.
#[test]
fn device_receipt_reports_the_adapter() -> Result<()> {
    if !gpu_enabled() {
        eprintln!("gx-gpu-tests=off target=gpu_curve_contract");
        return Ok(());
    }
    let renderer = renderer()?;
    let info = renderer.info();
    eprintln!(
        "gx-gpu-tests=on target=gpu_curve_contract adapter={} backend={} device_type={} msaa={}",
        info.adapter, info.backend, info.device_type, info.sample_count
    );
    assert_eq!(info.sample_count, 4);
    Ok(())
}

#[test]
fn quad_controls_use_the_matplotlib_cubic_formula() -> Result<()> {
    let path = quad_path(1)?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let command = outcome.prepared.commands()[0];
    // src/_path.h: cx1 = p0 + 2/3 (p1 - p0); cx2 = p2 + 2/3 (p1 - p2).
    // The encoded record is anchor-local, and the anchor is the first point.
    let anchor = [1.0_f32, 1.0];
    let expected1 = [
        anchor[0] + 2.0 / 3.0 * 4.0 - anchor[0],
        anchor[1] + 2.0 / 3.0 * 8.0 - anchor[1],
    ];
    let expected2 = [
        9.0 + 2.0 / 3.0 * -4.0 - f64::from(anchor[0]),
        1.0 + 2.0 / 3.0 * 8.0 - f64::from(anchor[1]),
    ];
    let expected2 = [expected2[0] as f32, expected2[1] as f32];
    assert!((command.p1[0] - expected1[0]).abs() < 1e-5);
    assert!((command.p1[1] - expected1[1]).abs() < 1e-5);
    assert!((command.p2[0] - expected2[0]).abs() < 1e-5);
    assert!((command.p2[1] - expected2[1]).abs() < 1e-5);
    assert_eq!(command.p0, [0.0, 0.0]);
    assert_eq!(command.p3, [8.0, 0.0]);
    assert!(!command.is_line());
    assert!(command.is_first());
    Ok(())
}

#[test]
fn close_path_is_accepted_by_the_model() {
    let data = PathData::new(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::LineTo([1.0, 1.0]),
        PathCommand::ClosePath,
    ]);
    assert!(data.is_ok());
    // Consecutive closes and a close after a move are also legal inputs.
    assert!(
        PathData::new(vec![
            PathCommand::MoveTo([0.0, 0.0]),
            PathCommand::ClosePath,
            PathCommand::ClosePath,
        ])
        .is_ok()
    );
}

#[test]
fn first_draw_command_must_be_a_move() {
    let error = PathData::new(vec![PathCommand::LineTo([1.0, 1.0])]).err();
    assert!(matches!(error, Some(PathError::FirstCommandNotMoveTo)));
}

#[test]
fn non_finite_control_point_is_rejected() {
    let error = PathData::new(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::QuadTo {
            control: [f64::NAN, 1.0],
            to: [2.0, 0.0],
        },
    ])
    .err();
    assert!(matches!(error, Some(PathError::NonFiniteCoordinate { .. })));
}

#[test]
fn prepare_reuses_the_encoding_across_frames() -> Result<()> {
    let path = cubic_path(3)?;
    let mut preparer = CurvePreparer::default();
    let first = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let capacity = first.prepared.point_capacity();
    let anchor = first.prepared.anchor();
    assert!(first.data_changed);
    assert_eq!(first.scanned_commands, 2);

    let again = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    assert!(!again.data_changed);
    assert_eq!(again.scanned_commands, 0);
    assert_eq!(again.prepared.point_capacity(), capacity);

    // A -> B -> A: the pan returns to the first view and must stay cached.
    let pan = LineView::from_ranges([1.0, 11.0], [0.0, 10.0], [640.0, 480.0], 100.0)?;
    let panned = preparer.prepare(&path, &pan, CurveTolerance::default())?;
    assert!(!panned.capacity_changed);
    assert_eq!(panned.scanned_commands, 0);
    let back = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    assert!(!back.data_changed);
    assert!(!back.capacity_changed);
    assert_eq!(back.prepared.anchor(), anchor);

    // A -> B -> C: a zoom must recompute the bound without rescanning commands.
    let zoom = LineView::from_ranges([0.0, 4.0], [0.0, 10.0], [640.0, 480.0], 100.0)?;
    let zoomed = preparer.prepare(&path, &zoom, CurveTolerance::default())?;
    assert!(zoomed.capacity_changed);
    assert_eq!(zoomed.scanned_commands, 0);
    assert!(zoomed.prepared.point_capacity() > capacity);
    let restored = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    assert!(restored.capacity_changed);
    assert_eq!(restored.prepared.point_capacity(), capacity);
    Ok(())
}

#[test]
fn capacity_limit_is_typed_at_prepare() -> Result<()> {
    let path = cubic_path(4)?;
    let mut preparer = CurvePreparer::new(
        CurveLimits {
            max_points: 8,
            ..CurveLimits::default()
        },
        CurveTolerance::default(),
    )?;
    let error = preparer.prepare(&path, &view()?, CurveTolerance::default());
    assert!(matches!(error, Err(LineError::LimitExceeded { .. })));
    Ok(())
}

#[test]
fn dash_curve_is_rejected_with_a_typed_error() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = quad_path(5)?;
    let mut renderer = renderer()?;
    let dash = matplotlib_gx_core::render::primitives::stroke::LineDash::new(
        &[4.0, 2.0],
        0.0,
        LineCap::Butt,
        LineJoin::Miter,
        4.0,
    )?;
    let result = renderer.draw_path(CurveRenderRequest {
        path: &path,
        view: view()?,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: Some(dash),
    });
    assert!(matches!(result, Err(e) if e.to_string().contains("dash curve path")));
    Ok(())
}

#[test]
fn frame_expansion_is_cached_across_pan_and_recomputed_on_zoom() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = quad_path(6)?;
    let mut renderer = renderer()?;
    let appearance = LineAppearance::default();
    let request = |view: LineView| CurveRenderRequest {
        path: &path,
        view,
        appearance,
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };

    renderer.draw_path(request(view()?))?;
    let stats = renderer.last_line_stats().ok_or("missing stats")?;
    assert_eq!(stats.curve_count, 1);
    assert_eq!(stats.curve_expansions, 1);
    assert!(stats.curve_command_upload_bytes > 0);
    assert_eq!(stats.curve_scanned_commands, 2);
    let first_points = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?
        .points;
    assert!(first_points > 2);

    // Pan: same scale, different translation. No upload, no expansion.
    let pan = LineView::from_ranges([2.0, 12.0], [0.0, 10.0], [640.0, 480.0], 100.0)?;
    renderer.draw_path(request(pan))?;
    let stats = renderer.last_line_stats().ok_or("missing stats")?;
    assert_eq!(stats.curve_expansions, 0);
    assert_eq!(stats.curve_command_upload_bytes, 0);
    assert_eq!(stats.curve_bound_upload_bytes, 0);
    assert_eq!(stats.curve_cap_upload_bytes, 0);
    assert_eq!(stats.curve_scanned_commands, 0);
    assert_eq!(
        renderer
            .read_path_status(path.id())?
            .ok_or("missing status")?
            .points,
        first_points
    );

    // Zoom: same commands, quadrupled screen scale on both axes. The flatness
    // criterion is scale covariant, so the absolute pixel deviation quadruples.
    // Agg's recursive bisection splits a level only when the bound crosses, and
    // a level gains one depth per 4x in scale, so a 2x zoom can stay at the same
    // leaf count; 4x always crosses. Agg 2.4 gives 64 leaves at both 48 and 96
    // px per unit and 120 leaves at 192 for this exact curve.
    let zoom = LineView::from_ranges([0.0, 2.5], [0.0, 2.5], [640.0, 480.0], 100.0)?;
    renderer.draw_path(request(zoom))?;
    let stats = renderer.last_line_stats().ok_or("missing stats")?;
    assert_eq!(stats.curve_expansions, 1);
    assert_eq!(stats.curve_command_upload_bytes, 0);
    assert!(stats.curve_bound_upload_bytes > 0);
    assert_eq!(stats.curve_scanned_commands, 0);
    let zoom_points = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?
        .points;
    assert!(zoom_points > first_points);
    Ok(())
}

#[test]
fn data_update_reuploads_commands_and_expands_once() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let mut path = quad_path(7)?;
    let mut renderer = renderer()?;
    renderer.draw_path(curve_request(&path)?)?;
    let before = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?
        .points;
    path.commit(
        PathUpdate::new(path.revisions().commit).with_data(PathData::new(vec![
            PathCommand::MoveTo([1.0, 5.0]),
            PathCommand::LineTo([5.0, 5.0]),
            PathCommand::CubicTo {
                control1: [6.0, 9.0],
                control2: [8.0, 1.0],
                to: [9.0, 5.0],
            },
        ])?),
    )?;
    renderer.draw_path(curve_request(&path)?)?;
    let stats: LineDrawStats = renderer.last_line_stats().ok_or("missing stats")?;
    assert_eq!(stats.curve_expansions, 1);
    assert!(stats.curve_command_upload_bytes > 0);
    assert!(stats.curve_scanned_commands > 0);
    let after = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?
        .points;
    assert_ne!(before, after);
    Ok(())
}

#[test]
fn depth_limit_fails_closed_and_reports_the_bit() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = cubic_path(8)?;
    let mut renderer = renderer()?;
    renderer.draw_path(CurveRenderRequest {
        path: &path,
        view: view()?,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits {
            max_subdivision_depth: 1,
            ..CurveLimits::default()
        },
        dash: None,
    })?;
    renderer.wait_for_last_draw(Duration::from_secs(30))?;
    let status = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?;
    assert_ne!(status.bits & CurveStatus::DEPTH, 0, "depth bit missing");
    let image = renderer.readback()?;
    // Fail closed: the suppressed draw leaves the background untouched.
    assert!(
        image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[0] >= 250),
        "a limited expansion rendered geometry"
    );
    Ok(())
}

#[test]
fn depth_limit_suppresses_round_caps_of_the_same_path() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    // Round caps used to be a direct draw outside the indirect records, so a
    // failed expansion still left two dots. Every stroke pass now reads the
    // same failure status.
    let path = cubic_path(10)?;
    let mut renderer = renderer()?;
    renderer.draw_path(CurveRenderRequest {
        path: &path,
        view: view()?,
        appearance: LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Round,
            ..LineAppearance::default()
        },
        tolerance: CurveTolerance::default(),
        limits: CurveLimits {
            max_subdivision_depth: 1,
            ..CurveLimits::default()
        },
        dash: None,
    })?;
    renderer.wait_for_last_draw(Duration::from_secs(30))?;
    let status = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?;
    assert_ne!(status.bits & CurveStatus::DEPTH, 0, "depth bit missing");
    let image = renderer.readback()?;
    let painted = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] < 250)
        .count();
    assert_eq!(
        painted, 0,
        "round caps survived a suppressed expansion: {painted} pixels"
    );
    Ok(())
}

#[test]
fn round_caps_stay_visible_after_a_clean_expansion() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = cubic_path(11)?;
    let mut renderer = renderer()?;
    let mut draw = |appearance: LineAppearance| -> Result<usize> {
        renderer.draw_path(CurveRenderRequest {
            path: &path,
            view: view()?,
            appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        let image = renderer.readback()?;
        Ok(image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] < 250)
            .count())
    };
    let butt = draw(LineAppearance {
        cap: LineCap::Butt,
        ..LineAppearance::default()
    })?;
    let round = draw(LineAppearance {
        cap: LineCap::Round,
        ..LineAppearance::default()
    })?;
    assert!(butt > 0, "the clean expansion painted nothing");
    assert!(
        round > butt,
        "round caps did not extend the stroke: butt={butt} round={round}"
    );
    Ok(())
}

#[test]
fn clean_expansion_reports_no_status_bits() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = quad_path(9)?;
    let mut renderer = renderer()?;
    renderer.draw_path(CurveRenderRequest {
        path: &path,
        view: view()?,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    })?;
    renderer.wait_for_last_draw(Duration::from_secs(30))?;
    let status = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?;
    assert!(status.is_clean());
    assert!(status.points > 2);
    Ok(())
}

/// Line records emit their start point and their end point, so the expanded
/// array is one known pair per subpath. Command order is therefore directly
/// observable: a scan that groups commands by thread residue would place
/// command 256 between commands 0 and 1 and swap two of these pairs.
#[test]
fn scan_preserves_command_order_at_workgroup_boundaries() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    for (slot, subpaths) in [255_usize, 256, 257, 512].into_iter().enumerate() {
        let mut commands = Vec::new();
        let mut expected = Vec::new();
        for index in 0..subpaths {
            let x = 0.1 + index as f64 * 0.018;
            let y = 0.5 + (index % 8) as f64 * 1.2;
            commands.push(PathCommand::MoveTo([x, y]));
            commands.push(PathCommand::LineTo([x + 0.008, y]));
            expected.push([x, y]);
            expected.push([x + 0.008, y]);
        }
        let path = path_from(100 + slot as u64, commands)?;
        let anchor = expected[0];
        let mut renderer = renderer()?;
        renderer.draw_path(curve_request(&path)?)?;
        let status = renderer
            .read_path_status(path.id())?
            .ok_or("missing status")?;
        assert!(status.is_clean(), "{subpaths} commands reported {status:?}");
        assert_eq!(status.points as usize, 2 * subpaths);
        let points = renderer
            .read_path_points(path.id())?
            .ok_or("missing points")?;
        assert_eq!(points.len(), 2 * subpaths);
        for (index, (point, data)) in points.iter().zip(expected.iter()).enumerate() {
            let want = [(data[0] - anchor[0]) as f32, (data[1] - anchor[1]) as f32];
            assert!(
                (point[0] - want[0]).abs() < 1e-5 && (point[1] - want[1]).abs() < 1e-5,
                "subpath {subpaths} point {index}: got {point:?}, want {want:?}"
            );
        }
    }
    Ok(())
}

/// Subpaths on separated y bands with different curvature produce different
/// leaf counts per command. Every point must stay inside its own band and the
/// bands must appear in command order.
#[test]
fn scan_orders_mixed_expansion_lengths() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let bands = [
        (0.5_f64, 0.0_f64, 9.9_f64),
        (3.5, 0.05, 1.1),
        (6.5, 0.40, 4.1),
        (9.5, 1.20, 9.9),
        (12.5, 1.20, 2.6),
    ];
    let mut commands = Vec::new();
    for (y, bulge, end) in bands {
        commands.push(PathCommand::MoveTo([0.1, y]));
        commands.push(PathCommand::CubicTo {
            control1: [0.1 + (end - 0.1) / 3.0, y - bulge],
            control2: [0.1 + 2.0 * (end - 0.1) / 3.0, y + bulge],
            to: [end, y],
        });
    }
    let path = path_from(200, commands)?;
    let mut renderer = renderer()?;
    let view = LineView::from_ranges([0.0, 10.0], [0.0, 16.0], [640.0, 480.0], 100.0)?;
    renderer.draw_path(CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    })?;
    let status = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?;
    assert!(status.is_clean());
    let points = renderer
        .read_path_points(path.id())?
        .ok_or("missing points")?;
    assert_eq!(points.len(), status.points as usize);

    let anchor = [0.1_f64, 0.5];
    let mut counts = [0_usize; 5];
    let mut last_band = 0_usize;
    for (index, point) in points.iter().enumerate() {
        let y = f64::from(point[1]) + anchor[1];
        let band = bands
            .iter()
            .position(|(centre, bulge, _)| (y - centre).abs() <= bulge + 0.01)
            .unwrap_or_else(|| panic!("point {index} at y={y} left every band"));
        assert!(
            band >= last_band,
            "point {index} returned to band {band} after {last_band}"
        );
        last_band = band;
        counts[band] += 1;
    }
    assert_eq!(
        counts[0] + counts[1] + counts[2] + counts[3] + counts[4],
        points.len()
    );
    for (band, count) in counts.iter().enumerate() {
        assert!(*count >= 2, "band {band} emitted {count} points");
    }
    let longest = *counts.iter().max().ok_or("missing expansion counts")?;
    let shortest = *counts.iter().min().ok_or("missing expansion counts")?;
    assert!(
        longest > shortest,
        "the fixture did not exercise mixed expansion lengths: {counts:?}"
    );
    Ok(())
}

/// The flatness criterion is a screen-space error bound, so the generated
/// chord must never leave a 0.25 px band around the true curve, in either
/// direction. Whole-image MAE and mask dilation cannot establish this.
#[test]
fn expansion_stays_within_the_screen_space_tolerance() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let cases: [(&str, Vec<PathCommand>); 5] = [
        (
            "quad",
            vec![
                PathCommand::MoveTo([1.0, 1.0]),
                PathCommand::QuadTo {
                    control: [5.0, 9.0],
                    to: [9.0, 1.0],
                },
            ],
        ),
        (
            "inflection",
            vec![
                PathCommand::MoveTo([1.0, 4.0]),
                PathCommand::CubicTo {
                    control1: [3.0, 10.0],
                    control2: [7.0, -2.0],
                    to: [9.0, 4.0],
                },
            ],
        ),
        (
            "cusp",
            vec![
                PathCommand::MoveTo([2.0, 5.0]),
                PathCommand::CubicTo {
                    control1: [8.0, 9.0],
                    control2: [2.0, 1.0],
                    to: [8.0, 5.0],
                },
            ],
        ),
        (
            "near-straight",
            vec![
                PathCommand::MoveTo([1.0, 5.0]),
                PathCommand::CubicTo {
                    control1: [4.0, 5.03],
                    control2: [6.0, 4.97],
                    to: [9.0, 5.0],
                },
            ],
        ),
        (
            "bulge",
            vec![
                PathCommand::MoveTo([0.2, 0.5]),
                PathCommand::CubicTo {
                    control1: [0.5, 9.5],
                    control2: [9.5, 9.5],
                    to: [9.8, 0.5],
                },
            ],
        ),
    ];
    let view = view()?;
    let scale = view.scale();
    let tolerance = CurveTolerance::default().max_error_px();
    for (slot, (name, commands)) in cases.into_iter().enumerate() {
        let path = path_from(300 + slot as u64, commands)?;
        let mut preparer = CurvePreparer::default();
        let outcome = preparer.prepare(&path, &view, CurveTolerance::default())?;
        let command = outcome.prepared.commands()[0];
        let control = [
            [f64::from(command.p0[0]), f64::from(command.p0[1])],
            [f64::from(command.p1[0]), f64::from(command.p1[1])],
            [f64::from(command.p2[0]), f64::from(command.p2[1])],
            [f64::from(command.p3[0]), f64::from(command.p3[1])],
        ];
        let mut renderer = renderer()?;
        renderer.draw_path(CurveRenderRequest {
            path: &path,
            view,
            appearance: LineAppearance::default(),
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        let status = renderer
            .read_path_status(path.id())?
            .ok_or("missing status")?;
        assert!(status.is_clean(), "{name} reported {status:?}");
        let local = renderer
            .read_path_points(path.id())?
            .ok_or("missing points")?;
        assert!(local.len() >= 2, "{name} emitted {} points", local.len());

        let to_screen = |point: [f64; 2]| [point[0] * scale[0], point[1] * scale[1]];
        let polyline: Vec<[f64; 2]> = local
            .iter()
            .map(|point| to_screen([f64::from(point[0]), f64::from(point[1])]))
            .collect();
        let samples: Vec<[f64; 2]> = (0..=4096)
            .map(|index| to_screen(cubic_point(&control, f64::from(index) / 4096.0)))
            .collect();

        let mut forward: f64 = 0.0;
        for sample in &samples {
            forward = forward.max(distance_to_polyline(*sample, &polyline));
        }
        let mut backward: f64 = 0.0;
        for vertex in &polyline {
            backward = backward.max(distance_to_samples(*vertex, &samples));
        }
        assert!(
            forward <= tolerance + 1e-3,
            "{name}: curve leaves the tolerance band by {forward:.4} px"
        );
        assert!(
            backward <= tolerance + 1e-3,
            "{name}: chord leaves the tolerance band by {backward:.4} px"
        );
    }
    Ok(())
}

/// Data-space point to framebuffer pixel. `screen.y` grows with the data axis
/// and the framebuffer row grows downward, so the row is flipped.
fn pixel_of(view: &LineView, data: [f64; 2], height: usize) -> [usize; 2] {
    let scale = view.scale();
    let origin = view.transform().data_origin();
    let x = (data[0] - origin[0]) * scale[0];
    let y = (data[1] - origin[1]) * scale[1];
    [x as usize, height - 1 - y as usize]
}

fn is_dark(
    image: &matplotlib_gx_core::render::RenderImage,
    point: [usize; 2],
    radius: usize,
) -> bool {
    let width = image.width as usize;
    let height = image.height as usize;
    for dy in point[1].saturating_sub(radius)..=(point[1] + radius).min(height - 1) {
        for dx in point[0].saturating_sub(radius)..=(point[0] + radius).min(width - 1) {
            let offset = (dy * width + dx) * 4;
            if image.rgba[offset] < 200 {
                return true;
            }
        }
    }
    false
}

fn dark_pixels(image: &matplotlib_gx_core::render::RenderImage) -> usize {
    image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] < 200)
        .count()
}

fn closed_triangle(id: u64) -> Result<Path2D> {
    path_from(
        id,
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([9.0, 1.0]),
            PathCommand::LineTo([5.0, 5.0]),
            PathCommand::ClosePath,
        ],
    )
}

#[test]
fn closed_path_paints_the_seam_and_ignores_the_cap_style() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = closed_triangle(400)?;
    let view = view()?;
    let mut renderer = renderer()?;
    let mut render = |appearance: LineAppearance| -> Result<Vec<u8>> {
        renderer.draw_path(CurveRenderRequest {
            path: &path,
            view,
            appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        Ok(renderer.readback()?.rgba)
    };
    let butt = render(LineAppearance {
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        miter_limit: 4.0,
    })?;
    let round = render(LineAppearance {
        cap: LineCap::Round,
        join: LineJoin::Miter,
        miter_limit: 4.0,
    })?;
    let square = render(LineAppearance {
        cap: LineCap::Square,
        join: LineJoin::Miter,
        miter_limit: 4.0,
    })?;
    let status = renderer
        .read_path_status(path.id())?
        .ok_or("missing status")?;
    assert!(status.is_clean(), "closed triangle reported {status:?}");
    assert_eq!(status.points, 5);

    // A closed subpath must not grow an end cap: all three cap styles have to
    // produce the same image, otherwise a cap leaked into the seam.
    assert_eq!(butt, round, "closed path reacted to the round cap style");
    assert_eq!(butt, square, "closed path reacted to the square cap style");

    let mut image = renderer.readback()?;
    image.rgba = butt;
    let seam = pixel_of(&view, [3.0, 3.0], image.height as usize);
    assert!(
        is_dark(&image, seam, 4),
        "the closing edge C -> A is missing at {seam:?}"
    );
    let corner = pixel_of(&view, [1.0, 1.0], image.height as usize);
    assert!(is_dark(&image, corner, 6), "the seam join is missing");
    Ok(())
}

#[test]
fn closed_triangle_differs_from_the_open_polyline_only_at_the_seam() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let closed = closed_triangle(401)?;
    let open = path_from(
        402,
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([9.0, 1.0]),
            PathCommand::LineTo([5.0, 5.0]),
        ],
    )?;
    let view = view()?;
    let mut renderer = renderer()?;
    let mut render = |path: &Path2D| -> Result<matplotlib_gx_core::render::RenderImage> {
        renderer.draw_path(CurveRenderRequest {
            path,
            view,
            appearance: LineAppearance::default(),
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        Ok(renderer.readback()?)
    };
    let closed_image = render(&closed)?;
    let open_image = render(&open)?;
    let seam = pixel_of(&view, [3.0, 3.0], closed_image.height as usize);
    assert!(
        is_dark(&closed_image, seam, 4),
        "closed path has no closing edge"
    );
    assert!(
        !is_dark(&open_image, seam, 2),
        "open path painted the closing edge"
    );
    assert!(
        dark_pixels(&closed_image) > dark_pixels(&open_image),
        "closing edge did not add coverage"
    );
    Ok(())
}

#[test]
fn closed_subpaths_do_not_connect_across_runs() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    // Two triangles. The second subpath starts at x = 11, so the gap between
    // them belongs to neither subpath.
    let split = path_from(
        403,
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([5.0, 1.0]),
            PathCommand::LineTo([3.0, 4.0]),
            PathCommand::ClosePath,
            PathCommand::MoveTo([11.0, 1.0]),
            PathCommand::LineTo([15.0, 1.0]),
            PathCommand::LineTo([13.0, 4.0]),
            PathCommand::ClosePath,
        ],
    )?;
    // The same geometry joined into one run. This is the negative control: it
    // must paint the gap, so the gap probe really detects a cross-run segment.
    let joined = path_from(
        404,
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([5.0, 1.0]),
            PathCommand::LineTo([3.0, 4.0]),
            PathCommand::ClosePath,
            PathCommand::LineTo([11.0, 1.0]),
            PathCommand::LineTo([15.0, 1.0]),
            PathCommand::LineTo([13.0, 4.0]),
            PathCommand::ClosePath,
        ],
    )?;
    let view = LineView::from_ranges([0.0, 16.0], [0.0, 10.0], [640.0, 480.0], 100.0)?;
    let mut renderer = renderer()?;
    let mut render = |path: &Path2D| -> Result<matplotlib_gx_core::render::RenderImage> {
        renderer.draw_path(CurveRenderRequest {
            path,
            view,
            appearance: LineAppearance::default(),
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        Ok(renderer.readback()?)
    };
    let split_image = render(&split)?;
    let joined_image = render(&joined)?;
    let gap = pixel_of(&view, [7.0, 1.0], split_image.height as usize);
    assert!(
        !is_dark(&split_image, gap, 3),
        "two closed subpaths were stroked as one run"
    );
    assert!(
        is_dark(&joined_image, gap, 3),
        "the negative control did not join the subpaths"
    );
    Ok(())
}

#[test]
fn mixed_open_and_closed_subpaths_cap_only_the_open_run() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    let path = path_from(
        405,
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([5.0, 1.0]),
            PathCommand::LineTo([3.0, 4.0]),
            PathCommand::ClosePath,
            PathCommand::MoveTo([1.0, 6.0]),
            PathCommand::LineTo([5.0, 6.0]),
            PathCommand::LineTo([3.0, 9.0]),
        ],
    )?;
    let view = view()?;
    let mut renderer = renderer()?;
    let mut render =
        |appearance: LineAppearance| -> Result<matplotlib_gx_core::render::RenderImage> {
            renderer.draw_path(CurveRenderRequest {
                path: &path,
                view,
                appearance,
                tolerance: CurveTolerance::default(),
                limits: CurveLimits::default(),
                dash: None,
            })?;
            renderer.wait_for_last_draw(Duration::from_secs(30))?;
            Ok(renderer.readback()?)
        };
    let butt = render(LineAppearance::default())?;
    let round = render(LineAppearance {
        cap: LineCap::Round,
        ..LineAppearance::default()
    })?;
    assert!(
        dark_pixels(&round) > dark_pixels(&butt),
        "the open subpath did not grow round caps"
    );
    // The closed seam sits at (1, 1); a round cap there would extend past the
    // corner. The open subpath's own cap lives at (1, 6), so a crop around the
    // closed seam must be identical for both cap styles.
    let closed_seam = pixel_of(&view, [1.0, 1.0], butt.height as usize);
    let width = butt.width as usize;
    let box_size = 12;
    let crop = |image: &matplotlib_gx_core::render::RenderImage| {
        let mut cropped = Vec::new();
        for dy in closed_seam[1] - box_size..=closed_seam[1] + box_size {
            for dx in closed_seam[0] - box_size..=closed_seam[0] + box_size {
                let offset = (dy * width + dx) * 4;
                cropped.extend_from_slice(&image.rgba[offset..offset + 4]);
            }
        }
        cropped
    };
    assert_eq!(
        crop(&butt),
        crop(&round),
        "the closed seam reacted to the cap style"
    );
    Ok(())
}

#[test]
fn degenerate_closed_run_caps_match_the_open_segment() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    // `A -> B -> A -> ClosePath` drops the trailing edge back to A, which leaves
    // the open run A -> B. Both Round caps must bracket that surviving run, so
    // the closed path has to render exactly like the plain open segment.
    let closed = thick_path(
        406,
        vec![
            PathCommand::MoveTo([2.0, 2.0]),
            PathCommand::LineTo([8.0, 5.0]),
            PathCommand::LineTo([2.0, 2.0]),
            PathCommand::ClosePath,
        ],
    )?;
    let open = thick_path(
        407,
        vec![
            PathCommand::MoveTo([2.0, 2.0]),
            PathCommand::LineTo([8.0, 5.0]),
        ],
    )?;
    let view = view()?;
    let appearance = LineAppearance {
        cap: LineCap::Round,
        ..LineAppearance::default()
    };
    let mut renderer = renderer()?;
    let mut render = |path: &Path2D| -> Result<matplotlib_gx_core::render::RenderImage> {
        renderer.draw_path(CurveRenderRequest {
            path,
            view,
            appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        Ok(renderer.readback()?)
    };
    let closed_image = render(&closed)?;
    let open_image = render(&open)?;
    let end = pixel_of(&view, [8.0, 5.0], closed_image.height as usize);
    assert!(
        is_dark(&closed_image, end, 2),
        "the closed run lost the cap at its far end"
    );
    assert_eq!(
        closed_image.rgba, open_image.rgba,
        "a dropped closing edge changed the cap pair"
    );
    Ok(())
}

#[test]
fn closed_seam_join_covers_a_returning_curve_corner() -> Result<()> {
    if !gpu_enabled() {
        return Ok(());
    }
    // The cubic returns exactly to A with a vertical end tangent, so the seam
    // turns 135 degrees on screen. Only a join pass that wraps the run's last
    // node to the first node's successor can fill the corner beside A.
    let open_commands = vec![
        PathCommand::MoveTo([4.0, 2.0]),
        PathCommand::LineTo([8.0, 6.0]),
        PathCommand::CubicTo {
            control1: [6.0, 6.0],
            control2: [4.0, 5.0],
            to: [4.0, 2.0],
        },
    ];
    let mut closed_commands = open_commands.clone();
    closed_commands.push(PathCommand::ClosePath);
    let closed = thick_path(408, closed_commands)?;
    let open = thick_path(409, open_commands)?;
    let view = view()?;
    let mut renderer = renderer()?;
    let mut render = |path: &Path2D,
                      appearance: LineAppearance|
     -> Result<matplotlib_gx_core::render::RenderImage> {
        renderer.draw_path(CurveRenderRequest {
            path,
            view,
            appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
        Ok(renderer.readback()?)
    };
    let round = render(
        &closed,
        LineAppearance {
            join: LineJoin::Round,
            ..LineAppearance::default()
        },
    )?;
    let bevel = render(
        &closed,
        LineAppearance {
            join: LineJoin::Bevel,
            ..LineAppearance::default()
        },
    )?;
    let miter = render(
        &closed,
        LineAppearance {
            join: LineJoin::Miter,
            ..LineAppearance::default()
        },
    )?;
    let open_round = render(
        &open,
        LineAppearance {
            join: LineJoin::Round,
            ..LineAppearance::default()
        },
    )?;
    // A closed run owns no end cap, so the cap mode cannot change the image.
    let capped = render(
        &closed,
        LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Bevel,
            ..LineAppearance::default()
        },
    )?;
    assert_eq!(capped.rgba, bevel.rgba, "a closed run grew an end cap");
    // 0.7 half widths along the exterior bisector of the seam: inside the round
    // join, outside both segment rectangles and outside the bevel chord.
    let probe = pixel_of(&view, [3.864, 1.638], round.height as usize);
    assert!(
        is_dark(&round, probe, 2),
        "the returning-curve seam has no round join at {probe:?}"
    );
    assert!(
        !is_dark(&bevel, probe, 2),
        "the probe sits inside the bevel chord"
    );
    assert!(
        !is_dark(&open_round, probe, 2),
        "the open control painted the seam corner"
    );
    // A 135 degree seam turns into a 2.6 half width miter spike, so a probe at
    // 1.5 half widths sits inside the miter and outside both rounded forms.
    let spike = pixel_of(&view, [3.709, 1.223], round.height as usize);
    assert!(
        is_dark(&miter, spike, 2),
        "the returning-curve seam has no miter spike at {spike:?}"
    );
    assert!(
        !is_dark(&round, spike, 2),
        "the round join reached 1.5 half widths"
    );
    assert!(
        !is_dark(&bevel, spike, 2),
        "the bevel chord reached 1.5 half widths"
    );
    assert!(
        dark_pixels(&round) > dark_pixels(&open_round),
        "the closed seam added no coverage"
    );
    Ok(())
}

fn cubic_point(control: &[[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let weights = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [
        weights[0] * control[0][0]
            + weights[1] * control[1][0]
            + weights[2] * control[2][0]
            + weights[3] * control[3][0],
        weights[0] * control[0][1]
            + weights[1] * control[1][1]
            + weights[2] * control[2][1]
            + weights[3] * control[3][1],
    ]
}

fn distance_to_segment(point: [f64; 2], start: [f64; 2], end: [f64; 2]) -> f64 {
    let dx = end[0] - start[0];
    let dy = end[1] - start[1];
    let length2 = dx * dx + dy * dy;
    if length2 == 0.0 {
        return ((point[0] - start[0]).powi(2) + (point[1] - start[1]).powi(2)).sqrt();
    }
    let t = (((point[0] - start[0]) * dx + (point[1] - start[1]) * dy) / length2).clamp(0.0, 1.0);
    let projected = [start[0] + t * dx, start[1] + t * dy];
    ((point[0] - projected[0]).powi(2) + (point[1] - projected[1]).powi(2)).sqrt()
}

fn distance_to_polyline(point: [f64; 2], polyline: &[[f64; 2]]) -> f64 {
    polyline
        .windows(2)
        .map(|pair| distance_to_segment(point, pair[0], pair[1]))
        .fold(f64::INFINITY, f64::min)
}

fn distance_to_samples(point: [f64; 2], samples: &[[f64; 2]]) -> f64 {
    samples
        .iter()
        .map(|sample| ((point[0] - sample[0]).powi(2) + (point[1] - sample[1]).powi(2)).sqrt())
        .fold(f64::INFINITY, f64::min)
}
