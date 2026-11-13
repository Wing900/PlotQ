use super::{
    LineAppearance, LineCap, LineError, LineJoin, LinePreparer, LineResourcePlan, LineView,
};
use crate::model::{Line2D, LineData, LineId, LineStyle};
use std::ops::Range;

use super::draw_ranges::{RoundPassRanges, round_pass_ranges};
use super::renderer::check_frame_id;

type RangeFixture = (Vec<Range<u32>>, RoundPassRanges, LineResourcePlan);

fn line(points: Vec<[f64; 2]>) -> Result<Line2D, Box<dyn std::error::Error>> {
    Ok(Line2D::new(
        LineId::new(1),
        LineData::from_points(points),
        LineStyle::default(),
    )?)
}

fn view() -> Result<LineView, Box<dyn std::error::Error>> {
    Ok(LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [800.0, 600.0],
        100.0,
    )?)
}

fn ranges_for(
    points: Vec<[f64; 2]>,
    cap: LineCap,
    join: LineJoin,
    arc_segments: u32,
) -> Result<RangeFixture, Box<dyn std::error::Error>> {
    let line = line(points)?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    let runs = outcome.prepared.runs().to_vec();
    let plan = LineResourcePlan::from_prepared_with(
        outcome.prepared,
        LineAppearance {
            cap,
            join,
            miter_limit: 4.0,
        },
        arc_segments,
    )?;
    let ranges = round_pass_ranges(&runs, cap, join, arc_segments)?;
    Ok((runs, ranges, plan))
}

#[test]
fn shader_extends_square_cap_only_at_open_run_ends() {
    let shader = include_str!("line.wgsl");
    assert!(shader.contains("u.cap_mode == 2u"));
    assert!(shader.contains("!has_next && u.cap_mode == 2u && !run_is_closed(run)"));
    assert!(shader.contains("!has_prev && u.cap_mode == 2u && !run_is_closed(run)"));
    assert!(shader.contains("start_left = p - dir * u.half_width + n * u.half_width;"));
    assert!(shader.contains("start_right = p - dir * u.half_width - n * u.half_width;"));
    assert!(shader.contains("end_left = p + dir * u.half_width + n * u.half_width;"));
    assert!(shader.contains("end_right = p + dir * u.half_width - n * u.half_width;"));
}

#[test]
fn closed_runs_are_marked_in_the_generated_run_id() {
    let shader = include_str!("curve/flatten.wgsl");
    assert!(shader.contains("const RUN_CLOSED: u32 = 0x80000000u;"));
    assert!(shader.contains("if ((cmd.flags & CMD_CLOSED) != 0u)"));
}

#[test]
fn closed_seam_join_wraps_to_the_next_node_of_the_run_start() {
    let shader = include_str!("line.wgsl");
    assert!(shader.contains("fn run_first_node(node: u32) -> u32 {"));
    // The search ends at or below `node`, so a closed run never reads the
    // capacity-sized tail past the written points.
    assert!(shader.contains("if (run_base(run_at(first + half - 1u)) >= base) {"));
    assert!(shader.contains("fn join_neighbours(node: u32) -> vec2<u32> {"));
    assert!(shader.contains("if (run_is_closed(run) && next_index == node) {"));
    // Both join passes must take their neighbours from the wrap helper; the
    // plain index pair leaves the returning-curve seam without a join.
    assert_eq!(
        shader
            .matches("let neighbours = join_neighbours(node);")
            .count(),
        2
    );
    assert_eq!(shader.matches("point_at(neighbours").count(), 4);
    assert!(!shader.contains("join_predecessor"));
    assert!(!shader.contains("run_last_node"));
}

#[test]
fn stale_frame_plan_is_rejected() {
    assert!(matches!(
        check_frame_id(1, 2),
        Err(LineError::StaleFramePlan {
            prepared: 1,
            current: 2
        })
    ));
    assert!(check_frame_id(2, 2).is_ok());
}

#[test]
fn two_point_cap_ranges_use_cap_stride_and_do_not_leak() -> Result<(), Box<dyn std::error::Error>> {
    // The endpoints are deliberately different so a wrong node decode
    // cannot be hidden by symmetric coordinates.
    let (_, ranges, plan) = ranges_for(
        vec![[0.0, 0.0], [10.0, 5.0]],
        LineCap::Round,
        LineJoin::Round,
        8,
    )?;
    assert_eq!(ranges.caps, vec![0..24, 24..48]);
    assert!(ranges.joins.is_empty());
    assert_eq!(ranges.caps[0].end - ranges.caps[0].start, 24);
    assert_eq!(ranges.caps[1].end - ranges.caps[1].start, 24);
    assert_eq!(plan.disc_vertex_count, 48);
    assert_eq!(plan.disc_draw_calls, 2);
    assert_eq!(plan.draw_calls, 3);
    Ok(())
}

#[test]
fn two_point_cap_ranges_scale_with_arc_segments() -> Result<(), Box<dyn std::error::Error>> {
    let (_, ranges, plan) = ranges_for(
        vec![[0.0, 0.0], [10.0, 5.0]],
        LineCap::Round,
        LineJoin::Miter,
        24,
    )?;
    assert_eq!(ranges.caps, vec![0..72, 72..144]);
    assert!(ranges.joins.is_empty());
    assert_eq!(plan.disc_vertex_count, 144);
    assert_eq!(plan.disc_draw_calls, 2);
    assert_eq!(plan.draw_calls, 4); // segment + join strip + two caps
    Ok(())
}

#[test]
fn multi_run_cap_and_join_ranges_match_resource_stats() -> Result<(), Box<dyn std::error::Error>> {
    let points = vec![
        [0.0, 0.0],
        [1.0, 1.0],
        [f64::NAN, 0.0],
        [3.0, 3.0],
        [4.0, 4.0],
        [5.0, 3.0],
    ];
    let (runs, ranges, plan) = ranges_for(points, LineCap::Round, LineJoin::Round, 8)?;
    assert_eq!(runs, vec![0..2, 2..5]);
    // Caps are virtual spaces at node indices, so the second run starts
    // at node 2 and ends at node 4. The gap at node 3 is intentional.
    assert_eq!(ranges.caps, vec![0..24, 24..48, 48..72, 96..120]);
    // Only the three-point run has one interior join node (node 3).
    assert_eq!(ranges.joins, vec![45..60]);
    assert_eq!(plan.disc_vertex_count, 111);
    assert_eq!(plan.disc_draw_calls, 5);
    assert_eq!(plan.draw_calls, 7);

    let cap_vertices: u64 = ranges
        .caps
        .iter()
        .map(|range| u64::from(range.end - range.start))
        .sum();
    let join_vertices: u64 = ranges
        .joins
        .iter()
        .map(|range| u64::from(range.end - range.start))
        .sum();
    assert_eq!(cap_vertices + join_vertices, plan.disc_vertex_count);
    assert_eq!(
        ranges.caps.len() + ranges.joins.len(),
        plan.disc_draw_calls as usize
    );
    Ok(())
}

#[test]
fn round_cap_with_butt_miter_bevel_and_round_join_keeps_ranges_consistent()
-> Result<(), Box<dyn std::error::Error>> {
    let points = vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]];
    for join in [LineJoin::Miter, LineJoin::Bevel, LineJoin::Round] {
        let (_, ranges, plan) = ranges_for(points.clone(), LineCap::Round, join, 8)?;
        assert_eq!(ranges.caps, vec![0..24, 48..72]);
        if join == LineJoin::Round {
            assert_eq!(ranges.joins, vec![15..30]);
            assert_eq!(plan.disc_draw_calls, 3);
            assert_eq!(plan.draw_calls, 4);
        } else {
            assert!(ranges.joins.is_empty());
            assert_eq!(plan.disc_draw_calls, 2);
            assert_eq!(plan.draw_calls, 4);
        }
        let cap_vertices: u64 = ranges
            .caps
            .iter()
            .map(|range| u64::from(range.end - range.start))
            .sum();
        let join_vertices: u64 = ranges
            .joins
            .iter()
            .map(|range| u64::from(range.end - range.start))
            .sum();
        assert_eq!(cap_vertices + join_vertices, plan.disc_vertex_count);
    }
    Ok(())
}

#[test]
fn butt_round_has_only_join_ranges() -> Result<(), Box<dyn std::error::Error>> {
    let (_, ranges, plan) = ranges_for(
        vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]],
        LineCap::Butt,
        LineJoin::Round,
        8,
    )?;
    assert!(ranges.caps.is_empty());
    assert_eq!(ranges.joins, vec![15..30]);
    assert_eq!(plan.disc_vertex_count, 15);
    assert_eq!(plan.disc_draw_calls, 1);
    assert_eq!(plan.draw_calls, 2);
    Ok(())
}
