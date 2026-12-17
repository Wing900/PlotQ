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

#[test]
fn solid_patch_matches_fresh_encoding_and_restores_length() -> Result<(), Box<dyn std::error::Error>>
{
    let mut model = line((0..10).map(|i| [i as f64, 0.]).collect())?;
    let v = view()?;
    let mut cache = LinePreparer::default();
    cache.prepare_draw(&model, &v, true)?;
    for (start, data) in [
        (2, vec![[2., 7.], [3., 5.]]),
        (9, vec![[8., 2.]]),
        (2, vec![[2., 1.]]),
    ] {
        model.replace_range(start, &data)?;
        let out = cache.prepare_draw(&model, &v, true)?;
        assert_eq!(out.scanned_points, data.len());
        let mut reference = LinePreparer::default();
        assert_eq!(
            out.prepared.points(),
            reference.prepare(&model, &v)?.prepared.points()
        );
    }
    let exact = cache.prepare(&model, &v)?;
    let mut reference = LinePreparer::default();
    let fresh = reference.prepare(&model, &v)?;
    assert_eq!(
        exact.prepared.data_total_length(),
        fresh.prepared.data_total_length()
    );
    assert_eq!(
        exact.prepared.max_abs_local(),
        fresh.prepared.max_abs_local()
    );
    Ok(())
}

#[test]
fn solid_patch_falls_back_at_topology_and_revision_boundaries()
-> Result<(), Box<dyn std::error::Error>> {
    let v = view()?;
    for (start, data) in [
        (0, vec![[1., 2.]]),
        (2, vec![[1., 0.]]),
        (2, vec![[3., 0.]]),
        (2, vec![[2., 1.], [2., 1.]]),
        (2, vec![[f64::NAN, 0.]]),
    ] {
        let mut model = line((0..6).map(|i| [i as f64, 0.]).collect())?;
        let mut cache = LinePreparer::default();
        cache.prepare_draw(&model, &v, true)?;
        model.replace_range(start, &data)?;
        let out = cache.prepare_draw(&model, &v, true)?;
        assert_eq!(out.scanned_points, 6);
        let mut reference = LinePreparer::default();
        let fresh = reference.prepare(&model, &v)?;
        assert_eq!(out.prepared.points(), fresh.prepared.points());
        assert_eq!(out.prepared.runs(), fresh.prepared.runs());
        model.replace_range(1, &[[1., 3.]])?;
        model.replace_range(2, &[[2., 3.]])?;
        assert_eq!(cache.prepare_draw(&model, &v, true)?.scanned_points, 6);
    }
    Ok(())
}

#[test]
fn solid_patch_precision_failure_recovers() -> Result<(), Box<dyn std::error::Error>> {
    let mut model = line(vec![[0., 0.], [1., 0.], [2., 0.]])?;
    let v = view()?;
    let mut cache = LinePreparer::default();
    cache.prepare_draw(&model, &v, true)?;
    model.replace_range(1, &[[1., 1e38]])?;
    assert!(matches!(
        cache.prepare_draw(&model, &v, true),
        Err(LineError::PrecisionBudgetExceeded { .. })
    ));
    model.replace_range(1, &[[1., 1000.]])?;
    assert_eq!(cache.prepare_draw(&model, &v, true)?.scanned_points, 3);
    model.replace_range(1, &[[1., 1.]])?;
    assert_eq!(cache.prepare_draw(&model, &v, true)?.scanned_points, 1);
    let zoom = LineView::from_ranges([0., 1.], [0., 0.1], [800., 600.], 100.)?;
    assert_eq!(cache.prepare_draw(&model, &zoom, true)?.scanned_points, 3);
    Ok(())
}

#[test]
fn long_and_short_runs_plan_actual_index_entries() -> Result<(), Box<dyn std::error::Error>> {
    let mut pts = vec![[0., 0.], [1., 0.], [f64::NAN, f64::NAN]];
    pts.extend((0..32771).map(|i| [i as f64 / 1000., 1.]));
    let model = line(pts)?;
    let mut cache = LinePreparer::default();
    let out = cache.prepare(&model, &view()?)?;
    let plan = LineResourcePlan::from_prepared(out.prepared)?;
    assert_eq!(plan.segment_vertex_count, 12 + 32770 * 6);
    assert_eq!(plan.join_vertex_count, 12 + 32769 * 6);
    assert_eq!(plan.draw_calls, 12);
    let round = LineResourcePlan::from_prepared_with(
        out.prepared,
        LineAppearance {
            join: LineJoin::Round,
            ..Default::default()
        },
        8,
    )?;
    assert_eq!(round.segment_vertex_count, plan.segment_vertex_count);
    assert_eq!(round.join_vertex_count, 0);
    assert_eq!(round.draw_calls, 6 + round.disc_draw_calls);
    Ok(())
}

#[test]
fn visible_span_preserves_crossings_and_reversals() -> Result<(), Box<dyn std::error::Error>> {
    let mut points: Vec<_> = (0..65537).map(|i| [i as f64 / 4096., 0.]).collect();
    points[32768] = [8., -1.];
    points[32769] = [8., 1.];
    let model = line(points)?;
    let mut cache = LinePreparer::default();
    let tight = LineView::from_ranges([7.9, 8.1], [-0.1, 0.1], [800., 600.], 96.)?;
    assert!(matches!(
        cache.prepare_draw(&model, &tight, true),
        Err(LineError::PrecisionBudgetExceeded { .. })
    ));
    for x in [[7.8, 8.2], [8.2, 7.8]] {
        let v = LineView::from_ranges(x, [-0.1, 0.1], [800., 600.], 96.)?;
        let out = cache.prepare_draw(&model, &v, true)?;
        let span = out
            .prepared
            .visible_span(&v, [800, 600], 1., LineAppearance::default())
            .ok_or("missing visibility bounds")?;
        assert!(span.start < 32768 && span.end > 32770 && span.len() < 8192);
        let round = LineAppearance {
            cap: LineCap::Round,
            ..Default::default()
        };
        assert!(
            out.prepared
                .visible_span(&v, [800, 600], 1., round)
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn visible_span_handles_shared_point_edits_and_wide_strokes()
-> Result<(), Box<dyn std::error::Error>> {
    let mut model = line((0..32769).map(|i| [-0.1, i as f64 / 4096.]).collect())?;
    let mut cache = LinePreparer::default();
    let v = view()?;
    let style = LineAppearance::default();
    let p = cache.prepare_draw(&model, &v, true)?.prepared;
    assert_eq!(p.visible_span(&v, [800, 600], 1., style), Some(0..0));
    assert_eq!(p.visible_span(&v, [800, 600], 4., style), Some(0..32769));
    model.replace_range(1024, &[[1., 1.]])?;
    let out = cache.prepare_draw(&model, &v, true)?;
    assert_eq!(out.scanned_points, 1);
    assert_eq!(
        out.prepared.visible_span(&v, [800, 600], 1., style),
        Some(0..2050)
    );
    model.replace_range(32768, &[[1., 2.]])?;
    let p = cache.prepare_draw(&model, &v, true)?.prepared;
    assert_eq!(p.visible_span(&v, [800, 600], 1., style), Some(0..32769));
    Ok(())
}

#[test]
fn solid_build_defers_length_until_public_or_dash_preparation()
-> Result<(), Box<dyn std::error::Error>> {
    let model = line(vec![[0., 0.], [3., 4.], [6., 8.]])?;
    let v = view()?;
    for public in [false, true] {
        let mut cache = LinePreparer::default();
        cache.prepare_draw(&model, &v, true)?;
        assert_eq!(cache.prepare_draw(&model, &v, true)?.scanned_points, 0);
        let exact = if public {
            cache.prepare(&model, &v)?
        } else {
            cache.prepare_draw(&model, &v, false)?
        };
        assert_eq!(exact.scanned_points, 3);
        assert_eq!(exact.prepared.data_total_length(), 10.);
        assert_eq!(cache.prepare(&model, &v)?.scanned_points, 0);
    }
    Ok(())
}

#[test]
fn dense_solid_matches_general_encoding() -> Result<(), Box<dyn std::error::Error>> {
    let v = view()?;
    let mut points: Vec<_> = (0..32768)
        .map(|i| [i as f64 / 4096., (i % 7) as f64])
        .collect();
    for pair in [
        [[1., 2.], [2., 3.]],
        [[1., 2.], [1. + 1e-12, 2.]],
        [[f64::NAN, 2.], [1., 3.]],
        [[1., 2.], [f64::INFINITY, 3.]],
    ] {
        points[500..502].copy_from_slice(&pair);
        let model = line(points.clone())?;
        let mut reference = LinePreparer::default();
        let mut solid = LinePreparer::default();
        let a = reference.prepare(&model, &v)?.prepared;
        let b = solid.prepare_draw(&model, &v, true)?.prepared;
        assert_eq!(a.anchor(), b.anchor());
        assert_eq!(a.max_abs_local(), b.max_abs_local());
        assert_eq!(a.points(), b.points());
        assert_eq!(a.runs(), b.runs());
    }
    points[501] = [1.0e39, 0.];
    let model = line(points)?;
    assert!(matches!(
        LinePreparer::default().prepare_draw(&model, &v, true),
        Err(LineError::PrecisionBudgetExceeded { .. })
    ));
    Ok(())
}

#[test]
fn sampled_storage_preserves_axis_precision_and_public_xy() -> Result<(), Box<dyn std::error::Error>>
{
    for (origin, step, cached) in [
        (0., 0.03125, false),
        (1_700_000_000., 0.001, true),
        (50., -0.001, true),
    ] {
        let n = 32769;
        let mut model = Line2D::new(
            LineId::new(9),
            LineData::sampled(origin, step, vec![1.; n])?,
            LineStyle::default(),
        )?;
        let v = LineView::from_ranges(
            [origin, origin + step * n as f64],
            [-3., 3.],
            [1200., 800.],
            72.,
        )?;
        let mut prep = LinePreparer::default();
        let solid = prep.prepare_draw(&model, &v, true)?.prepared;
        let axis = solid.axis.as_ref().ok_or("missing sample axis")?;
        assert_eq!(axis.cached.is_some(), cached);
        assert_eq!(solid.point_count(), n);
        for i in 0..n {
            let x = axis
                .cached
                .as_ref()
                .map_or_else(|| i as f32 * step as f32, |xs| xs[i]);
            assert_eq!(x, ((origin + step * i as f64) - origin) as f32);
        }
        let regular = prep.prepare(&model, &v)?.prepared;
        assert_eq!(regular.points().len(), n);
        assert!(regular.data_total_length() > 0.);
        let mut y = vec![2.; n];
        model.exchange_y(&mut y)?;
        assert_eq!(y[0], 1.);
        assert_eq!(model.data().points()[n - 1][1], 2.);
        assert!(prep.prepare_draw(&model, &v, true)?.prepared.axis.is_some());
        model.replace_range(1, &[[origin, 2.]])?;
        assert_eq!(
            prep.prepare_draw(&model, &v, true)?.prepared.point_count(),
            n - 1
        );
    }
    Ok(())
}

#[test]
fn parallel_encoding_keeps_cross_chunk_topology() -> Result<(), Box<dyn std::error::Error>> {
    let n = 131072;
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let split = if workers == 1 {
        n / 2
    } else {
        usize::div_ceil(n, workers)
    };
    let mut xy: Vec<_> = (0..n).map(|i| [i as f64 / 16384., 0.]).collect();
    xy[split] = xy[split - 1];
    xy[n - 2][1] = f64::NAN;
    let mut cache = LinePreparer::default();
    let v = view()?;
    let mut model = line(xy.clone())?;
    for index in [n - 2, split, 1] {
        model.commit(
            crate::model::LineUpdate::new(model.revisions().commit)
                .with_data(LineData::from_points(xy.clone())),
        )?;
        let mut reference = LinePreparer::default();
        let exact = reference.prepare(&model, &v)?.prepared;
        let dense = cache.prepare_draw(&model, &v, true)?.prepared;
        assert_eq!(dense.points(), exact.points());
        assert_eq!(dense.runs(), exact.runs());
        xy[index] = [index as f64 / 16384., 0.];
    }
    Ok(())
}
