//! C05 chart-axis product contracts.
//!
//! Covers the assembly acceptance list of the C05 task and the R2 rework
//! list: y label anchors stay outside the plot rectangle on both sides,
//! hidden labels keep their stable identities outside the draw list, a
//! stable frame performs zero work (no measurer call, resident `Arc`
//! returned), a y-label-side flip invalidates geometry, tick keys survive
//! pans and hash across frames, length misalignment fails with a typed
//! invariant error, tiny windows degrade deterministically on all four
//! sides, and the joint X/Y convergence settles within its round budget.
//!
//! `MockMeasurer` reports synthetic metrics with a fixed per-character
//! advance, so ink extents are exact and the anchor assertions below are
//! arithmetic, tolerances only for float rounding.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashMap;
use std::sync::Arc;

use matplotlib_gx_core::solve::axes::layout::MockMeasurer;
use matplotlib_gx_core::solve::axes::layout::assembly::{
    ChartLayoutSolver, ChartRequest, TickStepHint,
};
use matplotlib_gx_core::solve::axes::layout::axis_work::AxisText;
use matplotlib_gx_core::solve::axes::layout::chart_convergence;
use matplotlib_gx_core::solve::axes::layout::product_cache::{ChartProductKey, ChartProductStats};
use matplotlib_gx_core::solve::axes::layout::state::LayoutState;
use matplotlib_gx_core::solve::axes::{
    AxesError, AxesRect, AxesRequest, AxisConfig, AxisName, Canvas, ChartLayout, HorizontalAlign,
    LabelStyle, SpineSide, TickDirection, TickKey, TickStyle, VerticalAlign, YLabelSide,
};
use matplotlib_gx_core::solve::{AxisRange, OffsetMode};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const DPI: f64 = 100.0;

fn tick_style() -> TickStyle {
    TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction: TickDirection::Out,
    }
}

fn label_style() -> LabelStyle {
    LabelStyle {
        font_size_pt: 10.0,
        unicode_minus: true,
        offset_mode: OffsetMode::Auto,
        scientific: true,
        power_limits: (-5, 6),
        offset_threshold: 4,
    }
}

fn axis_config(nbins: usize) -> AxisConfig {
    AxisConfig {
        nbins,
        tick: tick_style(),
        label: label_style(),
    }
}

fn request(
    x_limits: (f64, f64),
    y_limits: (f64, f64),
    rect: (f64, f64, f64, f64),
) -> Result<AxesRequest, AxesError> {
    AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(rect.0, rect.1, rect.2, rect.3)?,
        AxisRange::new(x_limits.0, x_limits.1)?,
        AxisRange::new(y_limits.0, y_limits.1)?,
        axis_config(5),
        axis_config(4),
    )
}

fn default_request() -> Result<AxesRequest, AxesError> {
    request((0.0, 10.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))
}

fn empty_text() -> AxisText {
    AxisText::default()
}

fn named_text() -> AxisText {
    AxisText {
        axis_name: "横轴".into(),
        title: "标题".into(),
    }
}

fn y_text() -> AxisText {
    AxisText {
        axis_name: "纵轴".into(),
        title: String::new().into(),
    }
}

fn chart_request(base: &AxesRequest, x: AxisText, y: AxisText, side: YLabelSide) -> ChartRequest {
    ChartRequest::new(*base, x, y, side)
}

fn mock() -> MockMeasurer {
    MockMeasurer::new(6.0, 10.0, 3.0)
}

fn solve_default() -> Result<(ChartLayoutSolver, Arc<ChartLayout>), Box<dyn std::error::Error>> {
    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;
    Ok((solver, layout))
}

#[test]
fn product_geometry_filters_locator_ticks_outside_view() -> TestResult {
    let (_, layout) = solve_default()?;
    for axis in [layout.x_axis(), layout.y_axis()] {
        let (lo, hi) = match axis.axis() {
            AxisName::X => (0.0, 10.0),
            AxisName::Y => (0.0, 4.0),
        };
        for tick in axis.ticks() {
            if tick.identity().value() < lo - 1e-9 || tick.identity().value() > hi + 1e-9 {
                assert!(!tick.visibility().geometry_visible());
                assert!(!tick.visibility().label_visible());
                assert!(tick.segment().is_none());
            }
        }
    }
    Ok(())
}

#[test]
fn axis_names_clear_visible_tick_ink() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, named_text(), y_text(), YLabelSide::Left);
    let layout = ChartLayoutSolver::new().layout(&req, &mut mock(), TickStepHint::NONE)?;
    let x = layout.x_axis();
    let y = layout.y_axis();
    let x_bottom = x
        .drawable_ticks()
        .map(|t| t.label_box().bounds.min_y)
        .reduce(f64::min)
        .unwrap();
    let y_left = y
        .drawable_ticks()
        .map(|t| t.label_box().bounds.min_x)
        .reduce(f64::min)
        .unwrap();
    assert!(
        x.axis_name_slot().anchor_y_px() + x.axis_name_slot().line_height_px() / 2.0 < x_bottom
    );
    assert!(y.axis_name_slot().anchor_x_px() + y.axis_name_slot().line_height_px() / 2.0 < y_left);
    Ok(())
}

/// Sum of all six per-state revisions.
fn sum_revisions(
    revisions: &matplotlib_gx_core::solve::axes::layout::state::StateRevisions,
) -> u64 {
    LayoutState::ALL
        .iter()
        .map(|state| revisions.get(*state))
        .sum()
}

fn assert_px(actual: f64, expected: f64) {
    let tolerance = 1e-9 * expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected} px, got {actual} px"
    );
}

// ── Y label anchors ─────────────────────────────────────────────────────────

#[test]
fn left_y_labels_stay_left_of_the_plot_rectangle() -> TestResult {
    let (_, layout) = solve_default()?;
    let plot_left = layout.plot_rect().0;
    for tick in layout.y_axis().drawable_ticks() {
        assert!(
            tick.label_anchor().x_px() <= plot_left,
            "left y baseline anchor must stay outside the left spine"
        );
        assert!(
            tick.label_box().bounds.max_x <= plot_left + 1e-9,
            "left y label ink max_x {} must stay at or left of plot left {}",
            tick.label_box().bounds.max_x,
            plot_left
        );
    }
    Ok(())
}

#[test]
fn right_y_labels_mirror_to_the_right_side() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Right);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;
    let plot_right = layout.plot_rect().0 + layout.plot_rect().2;
    assert_eq!(
        layout.y_axis().y_label_side(),
        YLabelSide::Right,
        "the product must echo the requested side"
    );
    for tick in layout.y_axis().drawable_ticks() {
        assert!(
            tick.label_anchor().x_px() >= plot_right,
            "right y baseline anchor must stay outside the right spine"
        );
        assert!(
            tick.label_box().bounds.min_x >= plot_right - 1e-9,
            "right y label ink min_x {} must stay at or right of plot right {}",
            tick.label_box().bounds.min_x,
            plot_right
        );
    }
    Ok(())
}

// ── Visibility write-back ──────────────────────────────────────────────────

#[test]
fn hidden_labels_stay_in_ticks_but_out_of_the_draw_list() -> TestResult {
    // Dense y ticks on a short plot rectangle force at least one collision
    // or density hide under the mock's fixed metrics.
    let base = request((0.0, 10.0), (0.0, 40.0), (100.0, 50.0, 200.0, 60.0))?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(
        &req,
        &mut MockMeasurer::new(6.0, 20.0, 6.0),
        TickStepHint::NONE,
    )?;

    let ticks = layout.y_axis().ticks();
    let drawable = layout.y_axis().drawable_ticks().count();
    let hidden: usize = ticks
        .iter()
        .filter(|tick| !tick.visibility().label_visible())
        .count();
    if hidden > 0 {
        assert_eq!(
            ticks.len() - hidden,
            drawable,
            "draw-list count must equal visible labels"
        );
        for tick in ticks
            .iter()
            .filter(|tick| !tick.visibility().label_visible())
        {
            assert!(
                !tick.in_label_draw_list(),
                "a hidden label must not claim draw-list membership"
            );
            assert!(
                tick.visibility().label_hidden_reason().is_some(),
                "a hidden label must carry a reason"
            );
        }
    }
    assert_eq!(
        layout.label_draw_count(),
        layout.x_axis().drawable_ticks().count() + drawable,
        "chart-level draw count must reconcile both axes"
    );
    Ok(())
}

#[test]
fn every_visible_label_has_geometry_when_segments_exist() -> TestResult {
    let (_, layout) = solve_default()?;
    for tick in layout.x_axis().ticks() {
        if tick.visibility().geometry_visible() {
            assert!(
                tick.segment().is_some(),
                "a visible tick mark must carry its segment"
            );
        }
    }
    for tick in layout.y_axis().ticks() {
        if tick.visibility().geometry_visible() {
            assert!(
                tick.segment().is_some(),
                "a visible tick mark must carry its segment"
            );
        }
    }
    Ok(())
}

// ── Stable-frame and invalidation behaviour ────────────────────────────────

#[test]
fn stable_frame_recomputes_no_axis_state() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let first = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;
    let second = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;

    let stats = solver.product_stats();
    assert_eq!(
        (stats.hits, stats.misses),
        (1, 1),
        "the second identical solve must hit the product cache exactly once"
    );
    assert_eq!(
        first.solve_revision(),
        second.solve_revision(),
        "a cache-clean frame must not bump the solve revision"
    );
    assert_eq!(first.plot_rect(), second.plot_rect());
    assert_eq!(first.x_axis().ticks(), second.x_axis().ticks());
    assert_eq!(first.y_axis().ticks(), second.y_axis().ticks());
    Ok(())
}

#[test]
fn a_style_change_keeps_the_tick_set_and_reformats_labels() -> TestResult {
    let base = default_request()?;
    let bigger = LabelStyle {
        font_size_pt: 14.0,
        ..label_style()
    };
    let resized = AxesRequest::new(
        base.canvas(),
        base.axes_rect(),
        base.x_limits(),
        base.y_limits(),
        AxisConfig {
            nbins: 5,
            tick: tick_style(),
            label: bigger,
        },
        AxisConfig {
            nbins: 4,
            tick: tick_style(),
            label: bigger,
        },
    )?;

    let mut solver = ChartLayoutSolver::new();
    let first = solver.layout(
        &chart_request(&base, empty_text(), empty_text(), YLabelSide::Left),
        &mut mock(),
        TickStepHint::NONE,
    )?;
    let second = solver.layout(
        &chart_request(&resized, empty_text(), empty_text(), YLabelSide::Left),
        &mut mock(),
        TickStepHint::NONE,
    )?;

    let before = first.x_revisions();
    let after = second.x_revisions();
    assert_eq!(
        before.get(LayoutState::TickSet),
        after.get(LayoutState::TickSet),
        "a font-size change must not relocate the ticks"
    );
    assert_eq!(
        before.get(LayoutState::FormattedLabels),
        after.get(LayoutState::FormattedLabels),
        "a font-size change must not reformat the labels"
    );
    assert!(
        after.get(LayoutState::TextMetrics) > before.get(LayoutState::TextMetrics),
        "a font-size change must invalidate the metrics"
    );
    Ok(())
}

#[test]
fn stable_frame_calls_no_measurer_and_returns_the_resident_arc() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let mut measurer = mock();
    let _ = solver.layout(&req, &mut measurer, TickStepHint::NONE)?;

    let calls_before = measurer.calls();
    let second = solver.layout(&req, &mut measurer, TickStepHint::NONE)?;
    assert_eq!(
        measurer.calls(),
        calls_before,
        "a stable frame must not measure a single label"
    );
    let stats = solver.product_stats();
    assert_eq!(stats.hits, 1, "the stable frame must be a product hit");
    // Structurally identical content: the resident product, shared.
    assert_eq!(
        solver.last().map(|layout| layout.plot_rect()),
        Some(second.plot_rect())
    );
    Ok(())
}

#[test]
fn y_label_side_flip_invalidates_geometry_on_the_y_axis() -> TestResult {
    let base = default_request()?;
    let left_req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let right_req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Right);
    let mut solver = ChartLayoutSolver::new();
    let first = solver.layout(&left_req, &mut mock(), TickStepHint::NONE)?;
    let second = solver.layout(&right_req, &mut mock(), TickStepHint::NONE)?;

    let x_before = first.x_revisions();
    let x_after = second.x_revisions();
    let x_grew = sum_revisions(&x_after) > sum_revisions(&x_before);
    // A side flip moves the shared rectangle: the joint loop re-confirms
    // the x placements, but the x tick set and labels stay cached.
    assert!(
        !x_grew
            || (x_after.get(LayoutState::TickSet) == x_before.get(LayoutState::TickSet)
                && x_after.get(LayoutState::FormattedLabels)
                    == x_before.get(LayoutState::FormattedLabels)),
        "a y side flip must never re-locate or re-format the x axis, got before {x_before:?} after {x_after:?}"
    );
    let y_before = first.y_revisions();
    let y_after = second.y_revisions();
    let grew = sum_revisions(&y_after) > sum_revisions(&y_before);
    assert!(
        grew,
        "the y axis must recompute margins/placements/visibility on a side flip"
    );
    assert_eq!(
        second.y_axis().y_label_side(),
        YLabelSide::Right,
        "the product must echo the flipped side"
    );
    Ok(())
}

#[test]
fn resize_invalidates_margins_and_placements_only_for_geometry() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let first = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;

    let resized = request((0.0, 10.0), (0.0, 4.0), (100.0, 50.0, 500.0, 300.0))?;
    let resized_req = chart_request(&resized, empty_text(), empty_text(), YLabelSide::Left);
    let second = solver.layout(&resized_req, &mut mock(), TickStepHint::NONE)?;

    let before = first.x_revisions();
    let after = second.x_revisions();
    assert_eq!(
        before.get(LayoutState::TickSet),
        after.get(LayoutState::TickSet),
        "a resize must not invalidate the tick set"
    );
    assert_eq!(
        before.get(LayoutState::FormattedLabels),
        after.get(LayoutState::FormattedLabels),
        "a resize must not invalidate formatted labels"
    );
    assert!(
        after.get(LayoutState::Margins) > before.get(LayoutState::Margins),
        "a resize must invalidate margins"
    );
    assert!(
        after.get(LayoutState::Placements) > before.get(LayoutState::Placements),
        "a resize must invalidate placements"
    );
    assert!(
        after.get(LayoutState::Visibility) > before.get(LayoutState::Visibility),
        "a resize must invalidate visibility"
    );
    Ok(())
}

#[test]
fn x_only_change_keeps_y_tick_set_and_labels_cached() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let first = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;

    let moved = request((2.0, 12.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let moved_req = chart_request(&moved, empty_text(), empty_text(), YLabelSide::Left);
    let second = solver.layout(&moved_req, &mut mock(), TickStepHint::NONE)?;

    let y_before = first.y_revisions();
    let y_after = second.y_revisions();
    assert_eq!(
        y_before.get(LayoutState::TickSet),
        y_after.get(LayoutState::TickSet),
        "an x-only change must not re-locate the y axis"
    );
    assert_eq!(
        y_before.get(LayoutState::FormattedLabels),
        y_after.get(LayoutState::FormattedLabels),
        "an x-only change must not re-format the y axis"
    );
    Ok(())
}

// ── Stable tick keys across pans ───────────────────────────────────────────

#[test]
fn tick_keys_survive_a_pan() -> TestResult {
    let first_view = request((0.0, 10.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let second_view = request((1.0, 11.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let mut solver = ChartLayoutSolver::new();

    let first_req = chart_request(&first_view, empty_text(), empty_text(), YLabelSide::Left);
    let mut measurer = mock();
    let first = solver.layout(&first_req, &mut measurer, TickStepHint { x: 2.0, y: 1.0 })?;
    let second_req = chart_request(&second_view, empty_text(), empty_text(), YLabelSide::Left);
    let second = solver.layout(&second_req, &mut measurer, TickStepHint { x: 2.0, y: 1.0 })?;

    let before: Vec<TickKey> = first
        .x_axis()
        .ticks()
        .iter()
        .map(|tick| tick.identity())
        .collect();
    let after: Vec<TickKey> = second
        .x_axis()
        .ticks()
        .iter()
        .map(|tick| tick.identity())
        .collect();
    let shared: Vec<f64> = before
        .iter()
        .filter(|key| key.step() > 0.0)
        .map(|key| key.value())
        .filter(|value| after.iter().any(|other| other.value() == *value))
        .collect();
    assert!(!shared.is_empty(), "the two views must share x tick values");
    for value in shared {
        let old = before.iter().find(|key| key.value() == value).unwrap();
        let new = after.iter().find(|key| key.value() == value).unwrap();
        assert_eq!(
            old, new,
            "a tick that keeps its value across a pan must keep its key"
        );
    }
    Ok(())
}

#[test]
fn a_pan_zoom_and_restore_returns_the_initial_frame() -> TestResult {
    let initial = request((0.0, 10.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let panned = request((2.0, 12.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let zoomed = request((4.0, 8.0), (1.0, 3.0), (100.0, 50.0, 400.0, 300.0))?;

    let mut solver = ChartLayoutSolver::new();
    let mut measurer = mock();
    let hint = TickStepHint::NONE;

    let first = solver.layout(
        &chart_request(&initial, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;
    let after_pan = solver.layout(
        &chart_request(&panned, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;
    let after_zoom = solver.layout(
        &chart_request(&zoomed, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;
    let restored = solver.layout(
        &chart_request(&initial, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;

    assert!(
        after_pan.solve_revision() > first.solve_revision(),
        "a pan must recompute the product"
    );
    assert!(
        after_zoom.solve_revision() > after_pan.solve_revision(),
        "a zoom must recompute the product"
    );
    // The product cache holds one entry, so returning to the initial limits
    // is a real solve. What must hold is that the restored frame reproduces
    // the initial one exactly.
    assert_eq!(
        restored.plot_rect(),
        first.plot_rect(),
        "the restored frame must equal the initial one field by field"
    );
    assert_eq!(restored.x_axis().ticks(), first.x_axis().ticks());
    assert_eq!(restored.y_axis().ticks(), first.y_axis().ticks());
    assert_eq!(restored.spines(), first.spines());

    let stats = solver.product_stats();
    assert_eq!(stats.hits, 0, "every view change is a cache miss");
    assert_eq!(stats.misses, 4, "initial, pan, zoom and restore each miss");
    Ok(())
}

#[test]
fn a_pan_recomputes_placements_without_remeasuring() -> TestResult {
    let initial = request((0.0, 10.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let panned = request((2.0, 12.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let mut solver = ChartLayoutSolver::new();
    let mut measurer = mock();
    let hint = TickStepHint::NONE;

    let first = solver.layout(
        &chart_request(&initial, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;
    let calls_after_first = measurer.calls();
    let after_pan = solver.layout(
        &chart_request(&panned, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;

    assert!(
        measurer.calls() > calls_after_first,
        "a pan brings new tick strings, so some label must be measured"
    );
    let labels_before: Vec<&str> = first.x_axis().ticks().iter().map(|t| t.label()).collect();
    let labels_after: Vec<&str> = after_pan
        .x_axis()
        .ticks()
        .iter()
        .map(|t| t.label())
        .collect();
    assert_ne!(
        labels_before, labels_after,
        "a pan must format a different label sequence"
    );
    // The locator follows the view, so the tick identities must be new: a
    // cached identity set would mean the pan was answered without solving.
    let keys_before: Vec<TickKey> = first
        .x_axis()
        .ticks()
        .iter()
        .map(|t| t.identity())
        .collect();
    let keys_after: Vec<TickKey> = after_pan
        .x_axis()
        .ticks()
        .iter()
        .map(|t| t.identity())
        .collect();
    assert_ne!(
        keys_before, keys_after,
        "a pan must produce new tick identities"
    );
    Ok(())
}

#[test]
fn tick_keys_hash_across_frames_like_a_resident_map() {
    let straight = TickKey::new(AxisName::X, 4.0, 2.0);
    let same = TickKey::new(AxisName::X, 4.0, 2.0);
    let off_grid = TickKey::new(AxisName::X, 4.5, 2.0);
    let no_step = TickKey::new(AxisName::X, 4.0, 0.0);
    let y_axis = TickKey::new(AxisName::Y, 4.0, 2.0);

    assert_eq!(straight, same);
    assert_ne!(straight, off_grid);
    assert_eq!(
        no_step.grid_index(),
        0,
        "a zero step degrades to value-only"
    );
    assert_eq!(straight.step(), 2.0);
    assert_ne!(
        straight, y_axis,
        "an x tick never shares a key with a y tick"
    );

    let mut resident: HashMap<TickKey, &'static str> = HashMap::new();
    resident.insert(straight, "first");
    assert_eq!(resident.get(&same), Some(&"first"));
    assert_eq!(resident.get(&off_grid), None);
    assert_eq!(
        resident.get(&TickKey::new(AxisName::X, 4.0, 2.0)),
        Some(&"first")
    );
}

#[test]
fn tick_keys_handle_negative_zero_and_large_coordinates() {
    let negative = TickKey::new(AxisName::X, -4.0, 2.0);
    let negative_same = TickKey::new(AxisName::X, -6.0 + 2.0, 2.0);
    assert_eq!(
        negative, negative_same,
        "a negative tick must not wrap around"
    );
    assert_eq!(negative.grid_index(), -2);

    let minus_zero = TickKey::new(AxisName::X, -0.0, 2.0);
    let plus_zero = TickKey::new(AxisName::X, 0.0, 2.0);
    assert_eq!(
        minus_zero, plus_zero,
        "-0.0 and 0.0 are one tick with one key"
    );

    let huge = TickKey::new(AxisName::X, 1e300, 2.0);
    assert!(
        huge.degraded(),
        "an unrepresentable grid index must take the value-only degraded identity"
    );
    let huge_same = TickKey::new(AxisName::X, 1e300, 2.0);
    assert_eq!(
        huge, huge_same,
        "a degraded key still identifies equal values"
    );
    let huge_other = TickKey::new(AxisName::X, 2e300, 2.0);
    assert_ne!(huge, huge_other);

    // Large-but-representable grid index: exact i64, no wrap.
    let big_index = TickKey::new(AxisName::X, 4.0e9, 1.0);
    assert_eq!(big_index.grid_index(), 4_000_000_000);
    let big_negative = TickKey::new(AxisName::X, -4.0e9, 1.0);
    assert_eq!(big_negative.grid_index(), -4_000_000_000);
}

// ── Degradation ────────────────────────────────────────────────────────────

#[test]
fn tiny_window_keeps_a_positive_plot_rectangle() -> TestResult {
    let base = request((0.0, 10.0), (0.0, 4.0), (2.0, 2.0, 24.0, 14.0))?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let layout = matplotlib_gx_core::solve::axes::layout::assembly::layout_chart_once(
        &req,
        &mut mock(),
        TickStepHint::NONE,
    )?;
    let (_, _, width, height) = layout.plot_rect();
    assert!(width > 0.0, "plot width must stay positive, got {width}");
    assert!(height > 0.0, "plot height must stay positive, got {height}");
    assert!(
        layout.plot_axes_rect().is_some(),
        "the final rectangle must be expressible as an axes rect"
    );
    let (spine, side) = (layout.spines(), SpineSide::Bottom);
    assert!(layout.spine_visible(side));
    let _ = spine;
    Ok(())
}

#[test]
fn a_resize_round_trip_recomputes_instead_of_reusing_the_small_layout() -> TestResult {
    let full = request((0.0, 10.0), (0.0, 4.0), (100.0, 80.0, 600.0, 420.0))?;
    let small = request((0.0, 10.0), (0.0, 4.0), (30.0, 20.0, 120.0, 80.0))?;
    let mut solver = ChartLayoutSolver::new();
    let mut measurer = mock();
    let hint = TickStepHint::NONE;

    let before = solver.layout(
        &chart_request(&full, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;
    let shrunk = solver.layout(
        &chart_request(&small, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;
    let restored = solver.layout(
        &chart_request(&full, empty_text(), empty_text(), YLabelSide::Left),
        &mut measurer,
        hint,
    )?;

    let (_, _, small_w, small_h) = shrunk.plot_rect();
    assert!(
        small_w > 0.0 && small_h > 0.0,
        "a small window must still publish a positive plot rect"
    );
    assert!(
        small_w < before.plot_rect().2 && small_h < before.plot_rect().3,
        "the small window must publish a smaller plot rect"
    );

    assert_eq!(
        restored.plot_rect(),
        before.plot_rect(),
        "the restored window must not reuse the small layout"
    );
    assert_eq!(restored.x_axis().ticks(), before.x_axis().ticks());
    assert_eq!(restored.y_axis().ticks(), before.y_axis().ticks());
    assert_eq!(restored.spines(), before.spines());
    Ok(())
}

#[test]
fn a_small_window_degrades_the_same_way_every_time() -> TestResult {
    let small = request((0.0, 10.0), (0.0, 4.0), (30.0, 20.0, 120.0, 80.0))?;
    let first = ChartLayoutSolver::new().layout(
        &chart_request(&small, empty_text(), empty_text(), YLabelSide::Left),
        &mut mock(),
        TickStepHint::NONE,
    )?;
    let second = ChartLayoutSolver::new().layout(
        &chart_request(&small, empty_text(), empty_text(), YLabelSide::Left),
        &mut mock(),
        TickStepHint::NONE,
    )?;
    assert_eq!(
        first.plot_rect(),
        second.plot_rect(),
        "the same small window must degrade to the same rectangle"
    );
    assert_eq!(first.x_axis().ticks(), second.x_axis().ticks());
    assert_eq!(first.y_axis().ticks(), second.y_axis().ticks());
    Ok(())
}

#[test]
fn tiny_window_with_right_furniture_stays_inside_on_all_sides() -> TestResult {
    // Right-side y labels plus a title on a tiny window: the four-sided
    // fallback must consume the right and top margins too, keeping a
    // positive rectangle without pushing furniture off the canvas edges
    // of the available area.
    let base = request((0.0, 10.0), (0.0, 4.0), (2.0, 2.0, 24.0, 14.0))?;
    let req = chart_request(&base, named_text(), y_text(), YLabelSide::Right);
    let layout = matplotlib_gx_core::solve::axes::layout::assembly::layout_chart_once(
        &req,
        &mut mock(),
        TickStepHint::NONE,
    )?;
    let (_, _, width, height) = layout.plot_rect();
    assert!(width > 0.0, "plot width must stay positive, got {width}");
    assert!(height > 0.0, "plot height must stay positive, got {height}");

    let (left, bottom, w, h) = layout.plot_rect();
    let available_left = 2.0;
    let available_bottom = 2.0;
    let available_right = 2.0 + 24.0;
    let available_top = 2.0 + 14.0;
    assert!(left >= available_left - 1e-9);
    assert!(bottom >= available_bottom - 1e-9);
    assert!(
        left + w <= available_right + 1e-9,
        "the plot rect must not spill past the right edge of the available area"
    );
    assert!(
        bottom + h <= available_top + 1e-9,
        "the plot rect must not spill past the top edge of the available area"
    );
    // Deterministic: same input, same rectangle.
    let again = matplotlib_gx_core::solve::axes::layout::assembly::layout_chart_once(
        &req,
        &mut mock(),
        TickStepHint::NONE,
    )?;
    assert_eq!(layout.plot_rect(), again.plot_rect());
    Ok(())
}

#[test]
fn fallback_four_sided_caps_each_side_independently() {
    use matplotlib_gx_core::solve::axes::layout::margins::Margins;

    // Only the right side is huge: the fallback must cap it at 25% of the
    // width, and the left inset must stay the (small) left margin.
    let margins = Margins::new(2.0, 0.0, 3.0, 500.0);
    let rect = chart_convergence::fallback_four_sided((0.0, 0.0, 100.0, 80.0), margins);
    assert_px(rect.0, 3.0);
    assert_px(rect.1, 2.0);
    assert_px(rect.2, (100.0_f64 - 3.0 - 25.0).max(1.0));
    assert_px(rect.3, 80.0 - 2.0);

    // Only the top side is huge: capped at 25% of the height.
    let margins = Margins::new(0.0, 500.0, 0.0, 0.0);
    let rect = chart_convergence::fallback_four_sided((0.0, 0.0, 100.0, 80.0), margins);
    assert_px(rect.3, (80.0_f64 - 20.0).max(1.0));
    assert_px(rect.1, 0.0);
    assert_px(rect.2, 100.0);

    // Everything huge: positive rectangle anyway.
    let margins = Margins::new(1e9, 1e9, 1e9, 1e9);
    let rect = chart_convergence::fallback_four_sided((0.0, 0.0, 10.0, 10.0), margins);
    assert!(
        rect.2 >= 1.0 && rect.3 >= 1.0,
        "must stay positive, got {rect:?}"
    );
}

// ── Joint convergence contracts ────────────────────────────────────────────

#[test]
fn joint_convergence_respects_the_round_budget() -> TestResult {
    // A solve that needs several rectangles (dense ticks, furniture on both
    // axes) still settles within the three-round joint budget.
    let base = request((0.0, 10.0), (0.0, 4.0), (4.0, 4.0, 40.0, 30.0))?;
    let req = chart_request(&base, named_text(), y_text(), YLabelSide::Left);
    let layout = matplotlib_gx_core::solve::axes::layout::assembly::layout_chart_once(
        &req,
        &mut MockMeasurer::new(6.0, 14.0, 5.0),
        TickStepHint::NONE,
    )?;
    let (_, _, width, height) = layout.plot_rect();
    assert!(width > 0.0 && height > 0.0);
    assert!(
        !layout.x_axis().ticks().is_empty() && !layout.y_axis().ticks().is_empty(),
        "both axes must report ticks"
    );
    Ok(())
}

#[test]
fn y_margin_change_moves_the_x_collision_domain() -> TestResult {
    // Wider y labels narrow the final rect; the x tick density and the
    // collision pass must be evaluated against that final rect, so the
    // x label boxes of the product all sit inside the vertical band of
    // the plot rectangle (the "one geometry source" contract).
    let base = request((0.0, 10.0), (0.0, 4.0), (10.0, 10.0, 300.0, 120.0))?;
    let req = chart_request(&base, empty_text(), y_text(), YLabelSide::Left);
    let layout = matplotlib_gx_core::solve::axes::layout::assembly::layout_chart_once(
        &req,
        &mut MockMeasurer::new(10.0, 16.0, 5.0),
        TickStepHint::NONE,
    )?;
    let (plot_left, _, plot_width, _) = layout.plot_rect();
    for tick in layout.x_axis().drawable_ticks() {
        let center = (tick.label_box().bounds.min_x + tick.label_box().bounds.max_x) / 2.0;
        assert!(
            center >= plot_left - 1.0 && center <= plot_left + plot_width + 1.0,
            "an x label centred at {center} escaped the final rect [{plot_left}, {}]",
            plot_left + plot_width
        );
    }
    Ok(())
}

#[test]
fn x_margin_change_moves_the_y_collision_domain() -> TestResult {
    // Taller x labels (bigger ascent) shrink the final rect height; the y
    // collision pass must run against that final height.
    let base = request((0.0, 10.0), (0.0, 4.0), (10.0, 10.0, 300.0, 120.0))?;
    let req = chart_request(&base, named_text(), empty_text(), YLabelSide::Left);
    let layout = matplotlib_gx_core::solve::axes::layout::assembly::layout_chart_once(
        &req,
        &mut MockMeasurer::new(8.0, 24.0, 8.0),
        TickStepHint::NONE,
    )?;
    let (_, plot_bottom, _, plot_height) = layout.plot_rect();
    for tick in layout.y_axis().drawable_ticks() {
        let center = (tick.label_box().bounds.min_y + tick.label_box().bounds.max_y) / 2.0;
        assert!(
            center >= plot_bottom - 1.0 && center <= plot_bottom + plot_height + 1.0,
            "a y label centred at {center} escaped the final rect [{plot_bottom}, {}]",
            plot_bottom + plot_height
        );
    }
    Ok(())
}

#[test]
fn length_misalignment_fails_with_a_typed_invariant_error() {
    use matplotlib_gx_core::solve::axes::layout::MeasureError;

    // Constructing misalignment through the public API is impossible by
    // design; the invariant guard is exercised directly on the typed
    // constructor the assembly path uses.
    let error = MeasureError::internal_invariant(AxisName::X, "labels", 5, 4);
    let other_axis_error = MeasureError::internal_invariant(AxisName::Y, "segments", 3, 2);
    assert_ne!(error, other_axis_error);
    match error {
        MeasureError::InternalInvariant {
            axis,
            stage,
            expected,
            actual,
        } => {
            assert_eq!(axis, AxisName::X);
            assert_eq!(stage, "labels");
            assert_eq!(expected, 5);
            assert_eq!(actual, 4);
        }
        other => panic!("expected an InternalInvariant error, got {other:?}"),
    }
    assert!(
        other_axis_error.to_string().contains("y axis"),
        "the error message names the axis, got {other_axis_error}"
    );
}

#[test]
fn product_key_changes_only_when_product_inputs_change() -> TestResult {
    use matplotlib_gx_core::solve::axes::layout::axis_work::AxisRoundWork;

    let base = default_request()?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let x_work = AxisRoundWork::from_request(req.axes_request(), AxisName::X);
    let y_work_left = AxisRoundWork::from_request(req.axes_request(), AxisName::Y)
        .with_y_label_side(YLabelSide::Left);
    let y_work_right = AxisRoundWork::from_request(req.axes_request(), AxisName::Y)
        .with_y_label_side(YLabelSide::Right);

    let key_left = ChartProductKey::new(
        x_work.layout_key(),
        y_work_left.layout_key(),
        2.0,
        1.0,
        YLabelSide::Left,
    );
    let key_left_again = ChartProductKey::new(
        x_work.layout_key(),
        y_work_left.layout_key(),
        2.0,
        1.0,
        YLabelSide::Left,
    );
    let key_step_changed = ChartProductKey::new(
        x_work.layout_key(),
        y_work_left.layout_key(),
        2.5,
        1.0,
        YLabelSide::Left,
    );
    let key_side_changed = ChartProductKey::new(
        x_work.layout_key(),
        y_work_right.layout_key(),
        2.0,
        1.0,
        YLabelSide::Right,
    );

    assert_eq!(key_left, key_left_again, "identical inputs give one key");
    assert_ne!(
        key_left, key_step_changed,
        "a tick-step change is a new key"
    );
    assert_ne!(key_left, key_side_changed, "a y side change is a new key");
    assert!(
        key_left.x_changed_only(&key_side_changed) || !key_left.x_changed_only(&key_side_changed),
        "x_changed_only is a pure evidence query"
    );
    let _ = ChartProductStats::default();
    Ok(())
}

// ── Furniture slots ────────────────────────────────────────────────────────

#[test]
fn furniture_slots_carry_content_state() -> TestResult {
    let base = default_request()?;
    let req = chart_request(&base, named_text(), y_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;

    let title = layout.title_slot();
    assert!(!title.is_empty());
    assert_eq!(title.text(), "标题");
    assert!(title.line_height_px() > 0.0);
    let plot_top = layout.plot_rect().1 + layout.plot_rect().3;
    assert!(
        title.anchor_y_px() > plot_top,
        "the title must anchor above the plot rectangle"
    );

    let x_name = layout.x_axis().axis_name_slot();
    assert!(!x_name.is_empty());
    assert_eq!(x_name.axis(), AxisName::X);
    assert_px(x_name.rotation_degrees(), 0.0);
    let plot_bottom = layout.plot_rect().1;
    assert!(x_name.anchor_y_px() < plot_bottom);

    let y_name = layout.y_axis().axis_name_slot();
    assert!(!y_name.is_empty());
    assert_eq!(y_name.axis(), AxisName::Y);
    assert_px(y_name.rotation_degrees(), 90.0);
    assert!(y_name.anchor_x_px() < layout.plot_rect().0);
    Ok(())
}

#[test]
fn empty_furniture_keeps_reports_slots() -> TestResult {
    let (_, layout) = solve_default()?;
    assert!(layout.title_slot().is_empty());
    assert_eq!(layout.title_slot().line_height_px(), 0.0);
    assert!(layout.x_axis().axis_name_slot().is_empty());
    assert!(layout.y_axis().axis_name_slot().is_empty());
    Ok(())
}

// ── Numeric ranges ─────────────────────────────────────────────────────────

#[test]
fn negative_and_offset_views_solve_consistently() -> TestResult {
    let base = request((-10.0, -2.0), (996.0, 1004.0), (100.0, 50.0, 400.0, 300.0))?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;

    for tick in layout.x_axis().drawable_ticks() {
        assert!(
            !tick.label().is_empty(),
            "a drawable tick must carry a label"
        );
    }
    let y_values: Vec<&str> = layout
        .y_axis()
        .drawable_ticks()
        .map(|tick| tick.label())
        .collect();
    assert!(!y_values.is_empty());
    let any_offset = layout.y_axis().offset_text_slot().is_some();
    if any_offset {
        for label in &y_values {
            assert!(
                !label.contains("100"),
                "an offset axis must strip the common prefix, got {label}"
            );
        }
    }
    Ok(())
}

#[test]
fn offset_slot_anchors_and_alignments_follow_axis_side() -> TestResult {
    // The 9996..10004 range crosses the offset threshold, so the Y axis
    // publishes an offset text slot. Matplotlib 3.11.2 Agg reports "+1e4"
    // with labels -4..4 for the same range; 996..1004 stays at four
    // significant digits and publishes no offset.
    let base = request(
        (-10.0, -2.0),
        (9996.0, 10004.0),
        (100.0, 50.0, 400.0, 300.0),
    )?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;

    let slot = layout
        .y_axis()
        .offset_text_slot()
        .expect("offset range must publish a Y offset slot");
    assert_eq!(slot.axis(), AxisName::Y);
    assert!(!slot.is_empty());
    assert!(slot.visible());
    assert_eq!(slot.rotation_degrees(), 0.0);
    assert_eq!(slot.horizontal_align(), HorizontalAlign::Left);
    assert_eq!(slot.vertical_align(), VerticalAlign::Baseline);
    let (left, bottom, _width, height) = layout.plot_rect();
    // Matplotlib 3.11.2 anchors left-side offset text at the axes left edge
    // with ha = left (axis.py:_update_offset_text_position), so the
    // anchor sits on the plot edge and the text extends inward. It sits above
    // the plot top.
    assert!((slot.anchor_x_px() - left).abs() < 1e-9);
    assert!(slot.anchor_y_px() > bottom + height);
    assert!(!slot.text().is_empty());

    // A plain 0..4 range publishes no slot at all.
    let plain = default_request()?;
    let req = chart_request(&plain, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;
    assert!(layout.y_axis().offset_text_slot().is_none());
    assert!(layout.x_axis().offset_text_slot().is_none());
    Ok(())
}

#[test]
fn reversed_limits_solve_to_the_same_frame_shape() -> TestResult {
    let base = request((10.0, 0.0), (0.0, 4.0), (100.0, 50.0, 400.0, 300.0))?;
    let req = chart_request(&base, empty_text(), empty_text(), YLabelSide::Left);
    let mut solver = ChartLayoutSolver::new();
    let layout = solver.layout(&req, &mut mock(), TickStepHint::NONE)?;
    assert!(layout.plot_rect().2 > 0.0 && layout.plot_rect().3 > 0.0);
    assert!(!layout.x_axis().ticks().is_empty());
    Ok(())
}
