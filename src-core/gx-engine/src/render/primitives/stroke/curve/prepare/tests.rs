use super::{CurveCommand, CurveLimits, CurvePreparer, CurveTolerance, run_range};
use crate::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
use crate::render::primitives::stroke::LineView;

/// Flatten the staged line records of one run into the node sequence the
/// flatten pass would emit: the first record contributes its start point,
/// every record contributes its endpoint.
fn emitted_line_points(
    commands: &[CurveCommand],
    run_id: u32,
) -> Result<Vec<[f32; 2]>, Box<dyn std::error::Error>> {
    let mut points = Vec::new();
    for command in commands.iter().filter(|command| command.run_id == run_id) {
        assert!(command.is_line(), "helper supports straight records only");
        if command.is_first() {
            points.push(command.p0);
        }
        if points.last() != Some(&command.p3) {
            points.push(command.p3);
        }
    }
    Ok(points)
}

fn view() -> Result<LineView, Box<dyn std::error::Error>> {
    Ok(LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [800.0, 600.0],
        100.0,
    )?)
}

fn path(commands: Vec<PathCommand>) -> Result<Path2D, Box<dyn std::error::Error>> {
    Ok(Path2D::new(
        PathId::new(1),
        PathData::new(commands)?,
        LineStyle::default(),
    )?)
}

#[test]
fn line_and_quad_commands_become_cubic_records() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::LineTo([1.0, 1.0]),
        PathCommand::QuadTo {
            control: [2.0, 2.0],
            to: [3.0, 1.0],
        },
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    assert_eq!(outcome.prepared.command_count(), 2);
    assert_eq!(outcome.prepared.run_count(), 1);
    assert_eq!(outcome.prepared.cap_points().len(), 2);
    assert_eq!(
        outcome.prepared.commands()[0].flags & CurveCommand::LINE,
        CurveCommand::LINE
    );
    assert_eq!(
        outcome.prepared.commands()[0].flags & CurveCommand::FIRST,
        CurveCommand::FIRST
    );
    assert_eq!(
        outcome.prepared.commands()[1].flags & CurveCommand::FIRST,
        0
    );
    assert!(outcome.prepared.bounds()[0] >= 1);
    assert!(outcome.prepared.bounds()[1] > 1);
    assert_eq!(run_range(outcome.prepared.commands(), 0), 0..2);
    Ok(())
}

#[test]
fn multiple_open_subpaths_keep_run_ids_and_caps() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::LineTo([1.0, 0.0]),
        PathCommand::MoveTo([0.0, 1.0]),
        PathCommand::CubicTo {
            control1: [1.0, 1.0],
            control2: [2.0, 1.0],
            to: [3.0, 1.0],
        },
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    assert_eq!(outcome.prepared.run_count(), 2);
    assert_eq!(outcome.prepared.cap_points().len(), 4);
    assert_eq!(outcome.prepared.commands()[0].run_id, 0);
    assert_eq!(outcome.prepared.commands()[1].run_id, 1);
    assert_eq!(
        outcome.prepared.commands()[1].flags & CurveCommand::FIRST,
        CurveCommand::FIRST
    );
    Ok(())
}

#[test]
fn empty_and_single_move_paths_produce_no_draw() -> Result<(), Box<dyn std::error::Error>> {
    for commands in [vec![], vec![PathCommand::MoveTo([2.0, 3.0])]] {
        let path = path(commands)?;
        let mut preparer = CurvePreparer::default();
        let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
        assert_eq!(outcome.prepared.command_count(), 0);
        assert_eq!(outcome.prepared.point_capacity(), 0);
        assert!(outcome.prepared.cap_points().is_empty());
    }
    Ok(())
}

#[test]
fn zero_length_lines_collapse_without_caps() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([1.0, 1.0]),
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    assert_eq!(outcome.prepared.command_count(), 0);
    assert_eq!(outcome.prepared.run_count(), 0);
    Ok(())
}

#[test]
fn pan_reuses_bounds_and_scan_while_zoom_recomputes() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::CubicTo {
            control1: [1.0, 3.0],
            control2: [2.0, -3.0],
            to: [3.0, 0.0],
        },
    ])?;
    let mut preparer = CurvePreparer::default();
    let first = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let capacity = first.prepared.point_capacity();
    assert!(first.data_changed);
    assert!(first.capacity_changed);
    let pan = LineView::from_ranges([1.0, 11.0], [0.0, 10.0], [800.0, 600.0], 100.0)?;
    let second = preparer.prepare(&path, &pan, CurveTolerance::default())?;
    assert!(!second.data_changed);
    assert!(!second.capacity_changed);
    assert_eq!(second.prepared.point_capacity(), capacity);
    let zoom = LineView::from_ranges([0.0, 5.0], [0.0, 10.0], [800.0, 600.0], 100.0)?;
    let third = preparer.prepare(&path, &zoom, CurveTolerance::default())?;
    assert!(third.capacity_changed);
    assert!(third.prepared.point_capacity() >= capacity);
    Ok(())
}

#[test]
fn capacity_limit_is_typed() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::CubicTo {
            control1: [0.0, 100.0],
            control2: [100.0, 100.0],
            to: [100.0, 0.0],
        },
    ])?;
    let mut preparer = CurvePreparer::new(
        CurveLimits {
            max_segments_per_curve: 2,
            ..CurveLimits::default()
        },
        CurveTolerance::default(),
    )?;
    assert!(matches!(
        preparer.prepare(&path, &view()?, CurveTolerance::default()),
        Err(crate::render::primitives::stroke::LineError::LimitExceeded { .. })
    ));
    Ok(())
}

#[test]
fn closed_triangle_repeats_its_ends_and_has_no_caps() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([5.0, 1.0]),
        PathCommand::LineTo([3.0, 4.0]),
        PathCommand::ClosePath,
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.run_count(), 1);
    assert_eq!(prepared.closed_run_count(), 1);
    assert!(prepared.cap_points().is_empty());
    assert_eq!(prepared.commands().len(), 4);
    assert!(
        prepared
            .commands()
            .iter()
            .all(|command| command.is_closed_run())
    );
    let points = emitted_line_points(prepared.commands(), 0)?;
    assert_eq!(points.len(), 5);
    assert_eq!(prepared.point_capacity(), 5);
    // The closing chord is drawn first against the repeated last vertex,
    // and the seam join happens between nodes 1 and 2.
    assert_eq!(points[0], points[3]);
    assert_eq!(points[1], points[4]);
    assert_ne!(points[0], points[1]);
    assert_eq!(
        prepared.commands().iter().filter(|c| c.is_first()).count(),
        1
    );
    assert!(prepared.commands()[0].is_first());
    assert_eq!(prepared.commands()[0].run_id, 0);
    assert_eq!(run_range(prepared.commands(), 0), 0..4);
    Ok(())
}

#[test]
fn duplicate_start_is_dropped_before_closing() -> Result<(), Box<dyn std::error::Error>> {
    for commands in [
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([5.0, 1.0]),
            PathCommand::LineTo([3.0, 4.0]),
            PathCommand::LineTo([1.0, 1.0]),
            PathCommand::ClosePath,
        ],
        vec![
            PathCommand::MoveTo([1.0, 1.0]),
            PathCommand::LineTo([5.0, 1.0]),
            PathCommand::LineTo([3.0, 4.0]),
            PathCommand::ClosePath,
            PathCommand::ClosePath,
        ],
    ] {
        let path = path(commands)?;
        let mut preparer = CurvePreparer::default();
        let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
        let prepared = outcome.prepared;
        assert_eq!(prepared.closed_run_count(), 1);
        assert!(prepared.cap_points().is_empty());
        let points = emitted_line_points(prepared.commands(), 0)?;
        assert_eq!(points.len(), 5);
        assert_eq!(points[0], points[3]);
        assert_eq!(points[1], points[4]);
    }
    Ok(())
}

#[test]
fn two_point_closed_subpath_matches_the_open_segment() -> Result<(), Box<dyn std::error::Error>> {
    let open = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([5.0, 3.0]),
    ])?;
    let closed = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([5.0, 3.0]),
        PathCommand::ClosePath,
    ])?;
    let mut preparer = CurvePreparer::default();
    let open = preparer
        .prepare(&open, &view()?, CurveTolerance::default())?
        .prepared;
    let open_points = emitted_line_points(open.commands(), 0)?;
    let open_caps = open.cap_points().to_vec();
    let open_bounds = open.bounds().to_vec();
    let mut preparer = CurvePreparer::default();
    let closed = preparer
        .prepare(&closed, &view()?, CurveTolerance::default())?
        .prepared;
    assert_eq!(closed.closed_run_count(), 0);
    assert_eq!(closed.cap_points(), open_caps.as_slice());
    assert_eq!(closed.bounds(), open_bounds.as_slice());
    assert_eq!(emitted_line_points(closed.commands(), 0)?, open_points);
    assert!(
        !closed
            .commands()
            .iter()
            .any(|record| record.is_closed_run())
    );
    Ok(())
}

#[test]
fn single_point_and_collapsed_subpaths_draw_nothing() -> Result<(), Box<dyn std::error::Error>> {
    for commands in [
        vec![PathCommand::MoveTo([2.0, 2.0]), PathCommand::ClosePath],
        vec![
            PathCommand::MoveTo([2.0, 2.0]),
            PathCommand::LineTo([2.0, 2.0]),
            PathCommand::ClosePath,
        ],
        vec![
            PathCommand::MoveTo([4.0, 4.0]),
            PathCommand::ClosePath,
            PathCommand::LineTo([4.0, 4.0]),
            PathCommand::ClosePath,
        ],
    ] {
        let path = path(commands)?;
        let mut preparer = CurvePreparer::default();
        let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
        assert_eq!(outcome.prepared.run_count(), 0);
        assert_eq!(outcome.prepared.point_capacity(), 0);
        assert!(outcome.prepared.cap_points().is_empty());
    }
    Ok(())
}

#[test]
fn closed_subpath_returning_to_its_start_is_stroked_open() -> Result<(), Box<dyn std::error::Error>>
{
    // Agg's `vertex_sequence::close(true)` drops the trailing vertex that
    // coincides with the subpath start, which leaves two vertices, so the
    // subpath is stroked as an open segment with caps.
    let path = path(vec![
        PathCommand::MoveTo([2.0, 2.0]),
        PathCommand::LineTo([3.0, 3.0]),
        PathCommand::LineTo([2.0, 2.0]),
        PathCommand::ClosePath,
        PathCommand::ClosePath,
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.run_count(), 1);
    assert_eq!(prepared.closed_run_count(), 0);
    assert_eq!(prepared.cap_points().len(), 2);
    assert_eq!(emitted_line_points(prepared.commands(), 0)?.len(), 2);
    Ok(())
}

#[test]
fn cap_endpoints_follow_the_topology_left_by_close() -> Result<(), Box<dyn std::error::Error>> {
    // `MoveTo(A) LineTo(B) LineTo(A) ClosePath` drops the trailing edge back to
    // A, which leaves the open run A -> B. Both caps must bracket that surviving
    // run, so the Round cap covers B instead of repeating A.
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([5.0, 1.0]),
        PathCommand::LineTo([1.0, 1.0]),
        PathCommand::ClosePath,
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.run_count(), 1);
    assert_eq!(prepared.closed_run_count(), 0);
    let points = emitted_line_points(prepared.commands(), 0)?;
    assert_eq!(points, vec![[0.0, 0.0], [4.0, 0.0]]);
    assert_eq!(prepared.cap_points(), points.as_slice());
    Ok(())
}

#[test]
fn cap_endpoints_after_close_keep_the_next_subpath_intact() -> Result<(), Box<dyn std::error::Error>>
{
    // The dropped trailing edge belongs to the closed subpath; the subpath that
    // follows still caps its own two vertices.
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([5.0, 1.0]),
        PathCommand::LineTo([1.0, 1.0]),
        PathCommand::ClosePath,
        PathCommand::MoveTo([3.0, 1.0]),
        PathCommand::LineTo([5.0, 3.0]),
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.run_count(), 2);
    assert_eq!(
        prepared.cap_points(),
        &[[0.0, 0.0], [4.0, 0.0], [2.0, 0.0], [4.0, 2.0]]
    );
    Ok(())
}

#[test]
fn closed_curve_and_line_mix_uses_one_seam_join() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([6.0, 1.0]),
        PathCommand::QuadTo {
            control: [7.0, 4.0],
            to: [4.0, 5.0],
        },
        PathCommand::CubicTo {
            control1: [2.0, 6.0],
            control2: [1.0, 4.0],
            to: [1.0, 1.0],
        },
        PathCommand::ClosePath,
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.closed_run_count(), 1);
    assert!(prepared.cap_points().is_empty());
    assert!(
        prepared
            .commands()
            .iter()
            .all(|command| command.is_closed_run())
    );
    // The subpath returns exactly to its start, so no seam chord is added
    // and the run keeps the subpath's own records.
    assert_eq!(prepared.commands().len(), 3);
    assert_eq!(
        prepared.commands().iter().filter(|c| c.is_first()).count(),
        1
    );
    // The run's last generated point is a duplicate of its first: the join pass
    // wraps that node's successor past the duplicate to pick up the outgoing
    // seam direction, while its live predecessor supplies the incoming one.
    let commands = prepared.commands();
    assert_eq!(commands[0].p0, commands[commands.len() - 1].p3);
    Ok(())
}

#[test]
fn closed_seam_is_added_when_the_last_vertex_differs_from_the_start()
-> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([6.0, 1.0]),
        PathCommand::CubicTo {
            control1: [7.0, 4.0],
            control2: [4.0, 6.0],
            to: [2.0, 5.0],
        },
        PathCommand::ClosePath,
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.commands().len(), 4);
    assert!(prepared.commands()[0].is_first());
    assert!(prepared.commands()[0].is_line());
    assert!(prepared.commands()[3].is_line());
    assert!(!prepared.commands()[3].is_first());
    assert!(prepared.cap_points().is_empty());
    Ok(())
}

#[test]
fn mixed_open_and_closed_subpaths_cap_only_the_open_runs() -> Result<(), Box<dyn std::error::Error>>
{
    let path = path(vec![
        PathCommand::MoveTo([0.0, 0.0]),
        PathCommand::LineTo([2.0, 0.0]),
        PathCommand::LineTo([1.0, 2.0]),
        PathCommand::ClosePath,
        PathCommand::MoveTo([3.0, 0.0]),
        PathCommand::LineTo([5.0, 0.0]),
        PathCommand::LineTo([4.0, 2.0]),
        PathCommand::ClosePath,
        PathCommand::MoveTo([6.0, 0.0]),
        PathCommand::LineTo([8.0, 2.0]),
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.run_count(), 3);
    assert_eq!(prepared.closed_run_count(), 2);
    assert_eq!(prepared.cap_points().len(), 2);
    assert!(prepared.commands()[..4].iter().all(|c| c.is_closed_run()));
    assert!(prepared.commands()[4..8].iter().all(|c| c.is_closed_run()));
    assert!(prepared.commands()[8..].iter().all(|c| !c.is_closed_run()));
    assert_eq!(prepared.commands()[4].run_id, 1);
    assert_eq!(prepared.commands()[8].run_id, 2);
    assert!(prepared.commands()[8].is_first());
    Ok(())
}

#[test]
fn draw_after_close_restarts_at_the_subpath_start() -> Result<(), Box<dyn std::error::Error>> {
    let path = path(vec![
        PathCommand::MoveTo([1.0, 1.0]),
        PathCommand::LineTo([5.0, 1.0]),
        PathCommand::LineTo([3.0, 4.0]),
        PathCommand::ClosePath,
        PathCommand::LineTo([7.0, 1.0]),
    ])?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.run_count(), 2);
    assert_eq!(prepared.closed_run_count(), 1);
    assert_eq!(prepared.cap_points().len(), 2);
    let restart = prepared
        .commands()
        .iter()
        .find(|command| command.run_id == 1)
        .ok_or("missing restarted run")?;
    assert!(restart.is_first());
    assert!(!restart.is_closed_run());
    let start = prepared.commands()[0].p3;
    assert_eq!(restart.p0, start);
    Ok(())
}

#[test]
fn close_with_512_commands_keeps_run_order() -> Result<(), Box<dyn std::error::Error>> {
    let mut commands = Vec::new();
    for index in 0..256 {
        let x = f64::from(index % 16);
        let y = f64::from(index / 16);
        commands.push(PathCommand::MoveTo([x, y]));
        commands.push(PathCommand::LineTo([x + 0.5, y + 0.5]));
        commands.push(PathCommand::LineTo([x + 0.25, y + 0.75]));
        commands.push(PathCommand::ClosePath);
    }
    commands.push(PathCommand::MoveTo([20.0, 20.0]));
    commands.push(PathCommand::LineTo([21.0, 21.0]));
    let path = path(commands)?;
    let mut preparer = CurvePreparer::default();
    let outcome = preparer.prepare(&path, &view()?, CurveTolerance::default())?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.closed_run_count(), 256);
    assert_eq!(prepared.run_count(), 257);
    assert_eq!(prepared.cap_points().len(), 2);
    let mut seen = 0_u32;
    for run in 0..prepared.run_count() {
        let range = run_range(prepared.commands(), run);
        assert!(!range.is_empty(), "run {run} lost its records");
        assert_eq!(range.start, seen as usize);
        seen += (range.end - range.start) as u32;
    }
    assert_eq!(seen as usize, prepared.commands().len());
    Ok(())
}
