//! GPU line boundary contracts. Compilation requires `--features gpu`.
//!
//! These cases exercise CPU preparation and typed validation only. Shader
//! execution, rasterization and image correctness require a separate explicit
//! GPU run authorization.

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::primitives::stroke::{
    LineAppearance, LineCap, LineCapabilities, LineError, LineJoin, LinePreparer, LineResourcePlan,
    LineSupport, LineView,
};

fn make_line(points: Vec<[f64; 2]>) -> Result<Line2D, Box<dyn std::error::Error>> {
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

#[test]
fn finite_runs_stay_separate_and_keep_adjacency() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![
        [0.0, 0.0],
        [1.0, 1.0],
        [f64::NAN, 0.0],
        [3.0, 3.0],
        [4.0, 4.0],
    ])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    assert_eq!(outcome.prepared.runs().len(), 2);
    assert_eq!(outcome.prepared.runs()[0], 0..2);
    assert_eq!(outcome.prepared.runs()[1], 2..4);
    let plan = LineResourcePlan::from_prepared(outcome.prepared)?;
    assert_eq!(plan.point_count, 4);
    assert_eq!(plan.point_bytes, 32);
    assert_eq!(plan.run_id_bytes, 16);
    assert_eq!(plan.segment_vertex_count, 24);
    assert_eq!(plan.join_vertex_count, 24);
    assert_eq!(plan.total_vertex_count, 48);
    assert_eq!(plan.run_count, 2);
    assert_eq!(plan.draw_calls, 4);
    Ok(())
}

#[test]
fn duplicate_points_collapse_and_short_runs_disappear() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![
        [0.0, 0.0],
        [0.0, 0.0],
        [1.0, 1.0],
        [f64::INFINITY, 0.0],
        [2.0, 2.0],
        [2.0, 2.0],
    ])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    assert_eq!(outcome.prepared.point_count(), 2);
    assert_eq!(outcome.prepared.runs().len(), 1);
    assert_eq!(outcome.prepared.runs()[0].start, 0);
    assert_eq!(outcome.prepared.runs()[0].end, 2);
    Ok(())
}

#[test]
fn view_change_reuses_points_without_data_scan() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]])?;
    let mut preparer = LinePreparer::default();
    let first = preparer.prepare(&line, &view()?)?;
    let pointer = first.prepared.points().as_ptr();
    let point_count = first.prepared.point_count();
    assert!(first.data_changed);
    assert!(first.view_changed);

    let second_view = LineView::from_ranges([0.0, 10.0], [0.0, 10.0], [800.0, 600.0], 96.0)?;
    let second = preparer.prepare(&line, &second_view)?;
    assert!(!second.data_changed);
    assert!(second.view_changed);
    assert_eq!(second.prepared.points().as_ptr(), pointer);
    assert_eq!(second.prepared.point_count(), point_count);
    Ok(())
}

#[test]
fn data_revision_reencodes_points() -> Result<(), Box<dyn std::error::Error>> {
    let mut line = make_line(vec![[0.0, 0.0], [1.0, 1.0]])?;
    let mut preparer = LinePreparer::default();
    let first = preparer.prepare(&line, &view()?)?;
    let first_revision = first.prepared.data_revision();
    line.commit(
        LineUpdate::new(line.revisions().commit)
            .with_data(LineData::from_points(vec![[2.0, 2.0], [3.0, 3.0]])),
    )?;
    let second = preparer.prepare(&line, &view()?)?;
    assert!(second.data_changed);
    assert_ne!(second.prepared.data_revision(), first_revision);
    assert_eq!(second.prepared.point_count(), 2);
    Ok(())
}

#[test]
fn preparer_identity_change_does_not_reuse_another_line() -> Result<(), Box<dyn std::error::Error>>
{
    let first_line = Line2D::new(
        LineId::new(11),
        LineData::from_points(vec![[0.0, 0.0], [1.0, 1.0]]),
        LineStyle::default(),
    )?;
    let second_line = Line2D::new(
        LineId::new(12),
        LineData::from_points(vec![[5.0, 5.0], [7.0, 10.0]]),
        LineStyle::default(),
    )?;
    assert_eq!(first_line.revisions().data, second_line.revisions().data);
    let mut preparer = LinePreparer::default();
    let first_anchor = {
        let outcome = preparer.prepare(&first_line, &view()?)?;
        outcome.prepared.anchor()
    };
    assert_eq!(first_anchor, [0.0, 0.0]);
    assert_eq!(preparer.line_id(), Some(first_line.id()));
    let (data_changed, data_revision, second_anchor, second_points) = {
        let outcome = preparer.prepare(&second_line, &view()?)?;
        (
            outcome.data_changed,
            outcome.prepared.data_revision(),
            outcome.prepared.anchor(),
            outcome.prepared.points().to_vec(),
        )
    };
    assert!(data_changed);
    assert_eq!(preparer.line_id(), Some(second_line.id()));
    assert_eq!(data_revision, second_line.revisions().data);
    assert_eq!(second_anchor, [5.0, 5.0]);
    assert_eq!(second_points, vec![[0.0, 0.0], [2.0, 5.0]]);
    Ok(())
}

#[test]
fn reversed_axis_scale_keeps_direction() -> Result<(), Box<dyn std::error::Error>> {
    let reversed = LineView::from_ranges([10.0, 0.0], [0.0, 10.0], [800.0, 600.0], 100.0)?;
    assert_eq!(reversed.scale(), [-80.0, 60.0]);
    Ok(())
}

#[test]
fn precision_budget_rejects_large_anchor_offset() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![[0.0, 0.0], [1.0, 0.0]])?;
    let far_view =
        LineView::from_ranges([1.0e12, 1.0e12 + 1.0], [-1.0, 1.0], [800.0, 600.0], 100.0)?;
    let mut preparer = LinePreparer::default();
    assert!(matches!(
        preparer.prepare(&line, &far_view),
        Err(LineError::PrecisionBudgetExceeded { .. })
    ));
    Ok(())
}

#[test]
fn appearance_scope_and_width_quantization_are_explicit() -> Result<(), Box<dyn std::error::Error>>
{
    assert!(
        LineAppearance {
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        }
        .validate()
        .is_ok()
    );
    assert!(
        LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        }
        .validate()
        .is_ok()
    );
    assert!(
        LineAppearance {
            cap: LineCap::Butt,
            join: LineJoin::Round,
            miter_limit: 4.0,
        }
        .validate()
        .is_ok()
    );
    assert!(
        LineAppearance {
            cap: LineCap::Square,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        }
        .validate()
        .is_ok()
    );
    assert_eq!(LineCapabilities::CURRENT.butt_cap, LineSupport::Implemented);
    assert_eq!(
        LineCapabilities::CURRENT.square_cap,
        LineSupport::Implemented
    );
    assert_eq!(
        LineCapabilities::CURRENT.round_cap,
        LineSupport::Implemented
    );
    assert_eq!(
        LineCapabilities::CURRENT.round_join,
        LineSupport::Implemented
    );
    let view = view()?;
    assert_eq!(view.width_px(72.0)?, 100.0);
    assert_eq!(view.width_px(0.0)?, 0.0);
    assert!(view.width_px(-1.0).is_err());
    Ok(())
}

#[test]
fn square_cap_keeps_segment_geometry_and_draw_count() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    let prepared = outcome.prepared;
    let butt = LineResourcePlan::from_prepared_with(prepared, LineAppearance::default(), 8)?;
    let square = LineResourcePlan::from_prepared_with(
        prepared,
        LineAppearance {
            cap: LineCap::Square,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(square.segment_vertex_count, butt.segment_vertex_count);
    assert_eq!(square.join_vertex_count, butt.join_vertex_count);
    assert_eq!(square.disc_vertex_count, 0);
    assert_eq!(square.disc_draw_calls, 0);
    assert_eq!(square.draw_calls, butt.draw_calls);
    assert_eq!(square.total_vertex_count, butt.total_vertex_count);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SquareEnds {
    start_left: [f64; 2],
    start_right: [f64; 2],
    end_left: [f64; 2],
    end_right: [f64; 2],
}

/// Test-only reference for the WGSL square-cap terminal cross-sections.
///
/// `first` and `last` are screen-space endpoints. The start edge is moved
/// backward along the outgoing direction, and the last edge forward along the
/// incoming direction, by half_width. Both edges keep the same left/right
/// normal ordering as the Butt segment strip.
fn square_ends(
    first: [f64; 2],
    start_next: [f64; 2],
    end_prev: [f64; 2],
    last: [f64; 2],
    half_width: f64,
) -> SquareEnds {
    let normalize = |v: [f64; 2]| {
        let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
        if len <= 1e-6 {
            return [0.0, 0.0];
        }
        [v[0] / len, v[1] / len]
    };
    let perp = |v: [f64; 2]| [-v[1], v[0]];
    let start_dir = normalize([start_next[0] - first[0], start_next[1] - first[1]]);
    let start_n = perp(start_dir);
    let end_dir = normalize([last[0] - end_prev[0], last[1] - end_prev[1]]);
    let end_n = perp(end_dir);
    SquareEnds {
        start_left: [
            first[0] - start_dir[0] * half_width + start_n[0] * half_width,
            first[1] - start_dir[1] * half_width + start_n[1] * half_width,
        ],
        start_right: [
            first[0] - start_dir[0] * half_width - start_n[0] * half_width,
            first[1] - start_dir[1] * half_width - start_n[1] * half_width,
        ],
        end_left: [
            last[0] + end_dir[0] * half_width + end_n[0] * half_width,
            last[1] + end_dir[1] * half_width + end_n[1] * half_width,
        ],
        end_right: [
            last[0] + end_dir[0] * half_width - end_n[0] * half_width,
            last[1] + end_dir[1] * half_width - end_n[1] * half_width,
        ],
    }
}

#[test]
fn square_cap_extends_both_ends_half_width_in_screen_space() {
    let horizontal = square_ends(
        [100.0, 200.0],
        [300.0, 200.0],
        [100.0, 200.0],
        [300.0, 200.0],
        5.0,
    );
    assert_close(horizontal.start_left, [95.0, 205.0], 1e-12);
    assert_close(horizontal.start_right, [95.0, 195.0], 1e-12);
    assert_close(horizontal.end_left, [305.0, 205.0], 1e-12);
    assert_close(horizontal.end_right, [305.0, 195.0], 1e-12);

    let vertical = square_ends(
        [100.0, 100.0],
        [100.0, 300.0],
        [100.0, 100.0],
        [100.0, 300.0],
        5.0,
    );
    assert_close(vertical.start_left, [95.0, 95.0], 1e-12);
    assert_close(vertical.start_right, [105.0, 95.0], 1e-12);
    assert_close(vertical.end_left, [95.0, 305.0], 1e-12);
    assert_close(vertical.end_right, [105.0, 305.0], 1e-12);

    let diagonal = square_ends([0.0, 0.0], [100.0, 100.0], [0.0, 0.0], [100.0, 100.0], 5.0);
    assert_close(diagonal.start_left, [-7.071_067_811_865_475, 0.0], 1e-12);
    assert_close(diagonal.start_right, [0.0, -7.071_067_811_865_475], 1e-12);
    assert_close(diagonal.end_left, [100.0, 107.071_067_811_865_48], 1e-12);
    assert_close(diagonal.end_right, [107.071_067_811_865_48, 100.0], 1e-12);
}

#[test]
fn square_cap_uses_transformed_direction_for_reversed_axis()
-> Result<(), Box<dyn std::error::Error>> {
    let reversed = LineView::from_ranges([10.0, 0.0], [0.0, 10.0], [800.0, 600.0], 100.0)?;
    let first = reversed.transform().map([2.0, 5.0])?;
    let last = reversed.transform().map([8.0, 5.0])?;
    assert!(first[0] > last[0]);
    let ends = square_ends(first, last, first, last, 5.0);
    // Screen direction is right-to-left; both extensions still move outward.
    assert_close(ends.start_left, [first[0] + 5.0, first[1] - 5.0], 1e-12);
    assert_close(ends.start_right, [first[0] + 5.0, first[1] + 5.0], 1e-12);
    assert_close(ends.end_left, [last[0] - 5.0, last[1] - 5.0], 1e-12);
    assert_close(ends.end_right, [last[0] - 5.0, last[1] + 5.0], 1e-12);
    Ok(())
}

#[test]
fn square_cap_does_not_extend_a_zero_screen_direction() {
    let ends = square_ends([50.0, 50.0], [50.0, 50.0], [50.0, 50.0], [50.0, 50.0], 5.0);
    assert_eq!(ends.start_left, [50.0, 50.0]);
    assert_eq!(ends.start_right, [50.0, 50.0]);
    assert_eq!(ends.end_left, [50.0, 50.0]);
    assert_eq!(ends.end_right, [50.0, 50.0]);
}

#[test]
fn square_cap_keeps_nan_runs_separate() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![
        [1.0, 5.0],
        [4.0, 5.0],
        [f64::NAN, 0.0],
        [6.0, 5.0],
        [9.0, 5.0],
    ])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    assert_eq!(outcome.prepared.runs(), &[0..2, 2..4]);
    let plan = LineResourcePlan::from_prepared_with(
        outcome.prepared,
        LineAppearance {
            cap: LineCap::Square,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(plan.run_count, 2);
    assert_eq!(plan.draw_calls, 4);
    assert_eq!(plan.disc_vertex_count, 0);
    Ok(())
}

#[test]
fn round_plan_counts_caps_joins_and_runs() -> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![[0.0, 0.0], [5.0, 5.0], [10.0, 0.0]])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    let prepared = outcome.prepared;

    let baseline = LineResourcePlan::from_prepared_with(prepared, LineAppearance::default(), 8)?;
    assert_eq!(baseline.segment_vertex_count, 18);
    assert_eq!(baseline.join_vertex_count, 18);
    assert_eq!(baseline.disc_vertex_count, 0);
    assert_eq!(baseline.disc_draw_calls, 0);
    assert_eq!(baseline.total_vertex_count, 36);
    assert_eq!(baseline.draw_calls, 2);

    let both = LineResourcePlan::from_prepared_with(
        prepared,
        LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Round,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(both.segment_vertex_count, 18);
    assert_eq!(both.join_vertex_count, 0);
    assert_eq!(both.disc_vertex_count, 63);
    assert_eq!(both.disc_draw_calls, 3);
    assert_eq!(both.total_vertex_count, 81);
    assert_eq!(both.draw_calls, 4);

    let join_only = LineResourcePlan::from_prepared_with(
        prepared,
        LineAppearance {
            cap: LineCap::Butt,
            join: LineJoin::Round,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(join_only.join_vertex_count, 0);
    assert_eq!(join_only.disc_vertex_count, 15);
    assert_eq!(join_only.disc_draw_calls, 1);
    assert_eq!(join_only.draw_calls, 2);

    let cap_only = LineResourcePlan::from_prepared_with(
        prepared,
        LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(cap_only.join_vertex_count, 18);
    assert_eq!(cap_only.disc_vertex_count, 48);
    assert_eq!(cap_only.disc_draw_calls, 2);
    assert_eq!(cap_only.draw_calls, 4);

    assert!(matches!(
        LineResourcePlan::from_prepared_with(
            prepared,
            LineAppearance {
                cap: LineCap::Round,
                join: LineJoin::Miter,
                miter_limit: 4.0,
            },
            0,
        ),
        Err(LineError::InvalidConfiguration {
            name: "arc_segments"
        })
    ));
    Ok(())
}

#[test]
fn round_plan_counts_multiple_runs_without_crossing_breaks()
-> Result<(), Box<dyn std::error::Error>> {
    let line = make_line(vec![
        [0.0, 0.0],
        [1.0, 1.0],
        [f64::NAN, 0.0],
        [3.0, 3.0],
        [4.0, 4.0],
    ])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    let prepared = outcome.prepared;
    assert_eq!(prepared.runs().len(), 2);

    let both = LineResourcePlan::from_prepared_with(
        prepared,
        LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Round,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(both.segment_vertex_count, 24);
    assert_eq!(both.join_vertex_count, 0);
    assert_eq!(both.disc_vertex_count, 96);
    assert_eq!(both.disc_draw_calls, 4);
    assert_eq!(both.draw_calls, 6);

    let cap_only = LineResourcePlan::from_prepared_with(
        prepared,
        LineAppearance {
            cap: LineCap::Round,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(cap_only.disc_vertex_count, 96);
    assert_eq!(cap_only.disc_draw_calls, 4);
    assert_eq!(cap_only.draw_calls, 8);
    Ok(())
}

#[test]
fn round_join_on_two_point_run_has_no_disc_or_join_pass() -> Result<(), Box<dyn std::error::Error>>
{
    let line = make_line(vec![[0.0, 0.0], [10.0, 0.0]])?;
    let mut preparer = LinePreparer::default();
    let outcome = preparer.prepare(&line, &view()?)?;
    let plan = LineResourcePlan::from_prepared_with(
        outcome.prepared,
        LineAppearance {
            cap: LineCap::Butt,
            join: LineJoin::Round,
            miter_limit: 4.0,
        },
        8,
    )?;
    assert_eq!(plan.segment_vertex_count, 12);
    assert_eq!(plan.join_vertex_count, 0);
    assert_eq!(plan.disc_vertex_count, 0);
    assert_eq!(plan.disc_draw_calls, 0);
    assert_eq!(plan.draw_calls, 1);
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct JoinReference {
    a: [f64; 2],
    c: [f64; 2],
    m: [f64; 2],
    miter_ratio: f64,
    valid: bool,
}

/// Test-only reference for the WGSL outer-normal and miter equations.
fn join_reference(prev: [f64; 2], p: [f64; 2], next: [f64; 2], h: f64) -> JoinReference {
    let normalize = |v: [f64; 2]| {
        let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
        [v[0] / len, v[1] / len]
    };
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    let u = normalize([p[0] - prev[0], p[1] - prev[1]]);
    let v = normalize([next[0] - p[0], next[1] - p[1]]);
    let turn = cross(u, v);
    let dotv = dot(u, v);
    let sign = if turn > 0.0 { 1.0 } else { -1.0 };
    let n_prev = normalize([u[1] * sign, -u[0] * sign]);
    let n_next = normalize([v[1] * sign, -v[0] * sign]);
    let a = [p[0] + n_prev[0] * h, p[1] + n_prev[1] * h];
    let c = [p[0] + n_next[0] * h, p[1] + n_next[1] * h];
    let t = cross([c[0] - a[0], c[1] - a[1]], v) / turn;
    let m = [a[0] + t * u[0], a[1] + t * u[1]];
    let miter_ratio = ((m[0] - p[0]).powi(2) + (m[1] - p[1]).powi(2)).sqrt() / h;
    JoinReference {
        a,
        c,
        m,
        miter_ratio,
        valid: turn.abs() > 1e-6 && dotv > -0.999_999,
    }
}

fn assert_close(actual: [f64; 2], expected: [f64; 2], tolerance: f64) {
    assert!((actual[0] - expected[0]).abs() <= tolerance);
    assert!((actual[1] - expected[1]).abs() <= tolerance);
}

#[test]
fn miter_outer_normals_match_left_and_right_turns() {
    let left = join_reference([-1.0, 0.0], [0.0, 0.0], [0.0, 1.0], 1.0);
    assert!(left.valid);
    assert_close(left.a, [0.0, -1.0], 1e-12);
    assert_close(left.c, [1.0, 0.0], 1e-12);
    assert_close(left.m, [1.0, -1.0], 1e-12);
    assert!((left.miter_ratio - 2.0_f64.sqrt()).abs() <= 1e-12);

    let right = join_reference([-1.0, 0.0], [0.0, 0.0], [0.0, -1.0], 1.0);
    assert!(right.valid);
    assert_close(right.a, [0.0, 1.0], 1e-12);
    assert_close(right.c, [1.0, 0.0], 1e-12);
    assert_close(right.m, [1.0, 1.0], 1e-12);
}

#[test]
fn miter_ratio_and_hairpin_are_bounded_explicitly() {
    let shallow = join_reference([-1.0, 0.0], [0.0, 0.0], [0.866_025_403_784_438_6, 0.5], 1.0);
    assert!(shallow.valid);
    assert!((shallow.miter_ratio - 1.035_276_180_410_083).abs() <= 1e-12);

    let sharp = join_reference(
        [-1.0, 0.0],
        [0.0, 0.0],
        [-0.984_807_753_006_734_6, 0.173_648_177_666_869_36],
        1.0,
    );
    assert!(sharp.valid);
    assert!(sharp.miter_ratio > 4.0);

    let hairpin = join_reference([-1.0, 0.0], [0.0, 0.0], [-1.0, 0.0], 1.0);
    assert!(!hairpin.valid);
}
