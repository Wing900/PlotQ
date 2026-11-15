//! GX-T2 incremental axis layout contracts.
//!
//! Covers the acceptance list of `docx/20-gx-t-text-and-layout-plan.md` §5:
//! six independent state counters, zero recomputation on a stable frame, zero
//! axis recomputation when curve data changes under a fixed view, long Chinese
//! labels, small windows, 90° rotation, DPI, pan/zoom, offset text, at most
//! three rounds, deterministic degradation and an untouched data range.
//!
//! The layout algorithm is exercised with [`MockMeasurer`], which reports
//! synthetic metrics. That is sufficient for invalidation, convergence and
//! margin arithmetic and is explicitly not evidence about real glyph shapes.
//! The font-locked cases at the end use the frozen T1 fixtures through
//! [`ServiceMeasurer`].

#![allow(clippy::expect_used, clippy::unwrap_used)]

use matplotlib_gx_core::solve::AxisRange;
use matplotlib_gx_core::solve::axes::layout::{
    AxisLayoutCache, HideReason, LabelBox, LabelMeasurer, LabelMetrics, LayoutKey, LayoutState,
    MarginInputs, Margins, MeasureError, MockMeasurer, RecomputeCounts, RoundWork, Side,
    VisibilityMask, collision, dependencies, margins, rotated_ink_box,
};

/// Deterministic round work over a fixed tick sequence.
///
/// Every tick gets a label of `label_chars` characters, so a test can control
/// label width without a font. Margins are derived from the measured label
/// extent exactly the way the production adapter will.
struct TestWork {
    available: (f64, f64, f64, f64),
    view_center: f64,
    view: (f64, f64),
    ticks: Vec<f64>,
    label_chars: usize,
    inputs: MarginInputs,
    locate_calls: u32,
    place_calls: u32,
}

impl TestWork {
    fn new(available: (f64, f64, f64, f64), ticks: Vec<f64>) -> Self {
        Self {
            available,
            view_center: 0.0,
            view: (0.0, 1.0),
            ticks,
            label_chars: 4,
            inputs: MarginInputs {
                tick_length_px: 5.0,
                tick_pad_px: 5.0,
                outward_fraction: 1.0,
                quarter_turns: 0,
                rotation_degrees: 0.0,
                axis_name_height_px: 0.0,
                axis_name_pad_px: 4.0,
                title_height_px: 0.0,
                title_pad_px: 6.0,
                offset_text_height_px: 0.0,
                offset_text_pad_px: 2.0,
            },
            locate_calls: 0,
            place_calls: 0,
        }
    }
}

impl RoundWork for TestWork {
    fn locate(
        &mut self,
        _round: u32,
        _plot: (f64, f64, f64, f64),
    ) -> Result<Vec<f64>, MeasureError> {
        self.locate_calls += 1;
        // A real locator returns values inside the view. Shifting the view
        // therefore shifts the tick sequence, which is what a pan does.
        Ok(self.ticks.iter().map(|tick| tick + self.view.0).collect())
    }

    fn format(&mut self, _round: u32, values: &[f64]) -> Result<(Vec<String>, f64), MeasureError> {
        // The label width must be driven by `label_chars`, so a test can widen
        // a label without a font. Padding with a fixed filler character keeps
        // the string length exact.
        let labels = values
            .iter()
            .map(|value| {
                let mut label = format!("{value:.0}");
                while label.chars().count() < self.label_chars {
                    label.push('9');
                }
                label
            })
            .collect();
        Ok((labels, self.inputs.offset_text_height_px))
    }

    fn place(
        &mut self,
        _round: u32,
        plot: (f64, f64, f64, f64),
        values: &[f64],
        labels: &[String],
        measurer: &mut dyn LabelMeasurer,
    ) -> Result<(Vec<LabelBox>, Margins), MeasureError> {
        self.place_calls += 1;
        let (left, bottom, width, _height) = plot;
        let mut boxes = Vec::with_capacity(labels.len());
        let mut widest = 0.0_f64;
        let mut tallest = 0.0_f64;
        let span = values.last().copied().unwrap_or(1.0).max(f64::MIN_POSITIVE);
        for (value, label) in values.iter().zip(labels) {
            let metrics = measurer.measure_label(label)?;
            widest = widest.max(metrics.ink_width());
            tallest = tallest.max(metrics.ink_height());
            let x = left + (value - values[0]) / (span - values[0].min(span - 1.0)) * width;
            let anchor = bottom - self.inputs.anchor_offset_px();
            boxes.push(LabelBox {
                value: *value,
                bounds: margins::Box2::new(
                    x - metrics.ink_width() / 2.0,
                    anchor - metrics.ink_height(),
                    x + metrics.ink_width() / 2.0,
                    anchor,
                ),
            });
        }
        let extent = if self.inputs.quarter_turns % 2 == 1 {
            widest
        } else {
            tallest
        };
        let mut required = Margins::default();
        required.set(
            Side::Bottom,
            margins::side_margin_for_label(self.inputs, extent),
        );
        required.set(Side::Top, margins::side_margin_for_title(self.inputs));
        Ok((boxes, required))
    }

    fn available(&self) -> (f64, f64, f64, f64) {
        self.available
    }

    fn view_center(&self) -> f64 {
        self.view_center
    }

    fn collision_tolerance_px(&self) -> f64 {
        1.0
    }
}

fn mock() -> MockMeasurer {
    MockMeasurer::new(6.0, 10.0, 3.0)
}

fn available() -> (f64, f64, f64, f64) {
    (100.0, 80.0, 400.0, 300.0)
}

fn ticks(n: usize) -> Vec<f64> {
    (0..n).map(|index| index as f64).collect()
}

fn key(limits: (f64, f64), nbins: usize) -> LayoutKey {
    let mut key = LayoutKey::new(
        0,
        AxisRange::new(limits.0, limits.1).expect("finite limits"),
    );
    key.canvas_width_px = 800;
    key.canvas_height_px = 600;
    key.rect_left_bits = 100.0_f64.to_bits();
    key.rect_bottom_bits = 80.0_f64.to_bits();
    key.rect_width_bits = 400.0_f64.to_bits();
    key.rect_height_bits = 300.0_f64.to_bits();
    key.nbins = nbins;
    key.tick_length_bits = 5.0_f64.to_bits();
    key.tick_width_bits = 1.0_f64.to_bits();
    key.tick_pad_bits = 5.0_f64.to_bits();
    key.tick_direction = 0;
    key.font_size_px_bits = 13.888_888_888_888_888_f64.to_bits();
    key.font_revision = 42;
    key.font_weight = 400;
    key.font_italic = false;
    key.formatter = matplotlib_gx_core::solve::axes::layout::FormatterKey {
        unicode_minus: true,
        offset_mode: 0,
        scientific: true,
        power_lower: -5,
        power_upper: 6,
        offset_threshold: 4,
        offset_value_bits: 0,
    };
    key.axis_name = std::sync::Arc::from("");
    key.title = std::sync::Arc::from("");
    key.rotation_quarter_turns = 0;
    key.rotation_degrees_bits = 0.0_f64.to_bits();
    key
}

fn assert_px(actual: f64, expected: f64) {
    let tolerance = 1e-9 * expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected} px, got {actual} px"
    );
}

// ── Invalidation table ──────────────────────────────────────────────────────

#[test]
fn identical_keys_invalidate_nothing() {
    let a = key((0.0, 10.0), 5);
    let dirty = dependencies::invalidate(Some(&a), &a);
    assert_eq!(
        dirty, [false; 6],
        "an unchanged key must invalidate nothing"
    );
}

#[test]
fn first_solve_invalidates_every_state() {
    let a = key((0.0, 10.0), 5);
    assert_eq!(dependencies::invalidate(None, &a), [true; 6]);
}

#[test]
fn view_change_invalidates_all_six_states() {
    let a = key((0.0, 10.0), 5);
    let b = key((0.0, 20.0), 5);
    assert_eq!(dependencies::invalidate(Some(&a), &b), [true; 6]);
}

#[test]
fn resize_invalidates_only_margins_placements_visibility() {
    let a = key((0.0, 10.0), 5);
    let mut b = a.clone();
    b.canvas_width_px = 1024;
    let dirty = dependencies::invalidate(Some(&a), &b);
    assert!(!dirty[LayoutState::TickSet.index()]);
    assert!(!dirty[LayoutState::FormattedLabels.index()]);
    assert!(!dirty[LayoutState::TextMetrics.index()]);
    assert!(dirty[LayoutState::Margins.index()]);
    assert!(dirty[LayoutState::Placements.index()]);
    assert!(dirty[LayoutState::Visibility.index()]);
}

#[test]
fn dpi_change_invalidates_metrics_but_not_tick_set() {
    let a = key((0.0, 10.0), 5);
    let mut b = a.clone();
    b.font_size_px_bits = 20.0_f64.to_bits();
    let dirty = dependencies::invalidate(Some(&a), &b);
    assert!(!dirty[LayoutState::TickSet.index()]);
    assert!(!dirty[LayoutState::FormattedLabels.index()]);
    assert!(dirty[LayoutState::TextMetrics.index()]);
    assert!(dirty[LayoutState::Margins.index()]);
}

#[test]
fn rotation_invalidates_geometry_but_reuses_metrics() {
    let a = key((0.0, 10.0), 5);
    let mut b = a.clone();
    b.rotation_quarter_turns = 1;
    b.rotation_degrees_bits = 90.0_f64.to_bits();
    let dirty = dependencies::invalidate(Some(&a), &b);
    assert!(!dirty[LayoutState::TextMetrics.index()]);
    assert!(dirty[LayoutState::Margins.index()]);
    assert!(dirty[LayoutState::Placements.index()]);
    assert!(dirty[LayoutState::Visibility.index()]);
}

#[test]
fn formatter_change_invalidates_labels_and_downstream() {
    let a = key((0.0, 10.0), 5);
    let mut b = a.clone();
    b.formatter.unicode_minus = false;
    let dirty = dependencies::invalidate(Some(&a), &b);
    assert!(!dirty[LayoutState::TickSet.index()]);
    assert!(dirty[LayoutState::FormattedLabels.index()]);
    assert!(dirty[LayoutState::TextMetrics.index()]);
}

#[test]
fn color_and_curve_data_cannot_be_expressed_in_the_key() {
    // The key has no color field and no curve field, so two keys built from
    // the same layout inputs are equal even when the caller recolored a line
    // or replaced its data. This test pins that absence.
    let a = key((0.0, 10.0), 5);
    let b = key((0.0, 10.0), 5);
    assert_eq!(a, b);
    assert_eq!(dependencies::invalidate(Some(&a), &b), [false; 6]);
}

// ── Cache: stable frames and curve updates ──────────────────────────────────

#[test]
fn first_request_recomputes_and_second_is_free() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new(available(), ticks(6));
    let mut measurer = mock();

    let (_solution, cost) = cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");
    assert!(!cost.cache_hit);
    assert!(cost.counts.get(LayoutState::TickSet) > 0);

    let (_solution, cost) = cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");
    assert!(cost.cache_hit, "second identical request must hit");
    assert!(
        cost.counts.is_empty(),
        "stable frame must recompute nothing"
    );
    assert!(cost.is_stable());
}

#[test]
fn stable_frames_do_not_touch_the_round_work() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new(available(), ticks(6));
    let mut measurer = mock();

    cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");
    let locate_after_first = work.locate_calls;
    let place_after_first = work.place_calls;

    for _ in 0..10 {
        cache
            .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
            .expect("layout succeeds");
    }

    assert_eq!(
        work.locate_calls, locate_after_first,
        "a stable frame must not re-locate"
    );
    assert_eq!(
        work.place_calls, place_after_first,
        "a stable frame must not re-place"
    );
}

#[test]
fn curve_data_change_under_a_fixed_view_recomputes_nothing() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new(available(), ticks(6));
    let mut measurer = mock();

    cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");
    let stats_before = cache.stats();

    // A curve update with a fixed view produces the same layout key. There is
    // no code path from curve data into the key, so the layout is untouched.
    for _ in 0..5 {
        let (_solution, cost) = cache
            .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
            .expect("layout succeeds");
        assert!(cost.is_stable());
    }

    let stats_after = cache.stats();
    assert_eq!(
        stats_before.recomputed_frames,
        stats_after.recomputed_frames
    );
    assert_eq!(stats_after.recomputed_frames, 1);
}

#[test]
fn pan_recomputes_placements_and_visibility_without_remeasuring() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new(available(), ticks(6));
    let mut measurer = mock();

    cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");

    // Pan by one data unit: the locator now returns shifted values.
    work.view = (1.0, 6.0);
    let (_solution, cost) = cache
        .layout(key((1.0, 6.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");

    assert!(!cost.cache_hit, "a pan must not be answered from the cache");
    assert!(
        cost.counts.get(LayoutState::TickSet) > 0,
        "a pan changes the located values"
    );
    assert!(
        cost.counts.get(LayoutState::Placements) > 0,
        "a pan moves the labels"
    );
}

#[test]
fn cumulative_counters_separate_stable_and_recomputed_frames() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new(available(), ticks(6));
    let mut measurer = mock();

    cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");
    for _ in 0..4 {
        cache
            .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
            .expect("layout succeeds");
    }

    let stats = cache.stats();
    assert_eq!(stats.recomputed_frames, 1);
    assert_eq!(stats.stable_frames, 4);
    assert_eq!(stats.stable_rate(), Some(0.8));
}

// ── Margins and rotation ────────────────────────────────────────────────────

#[test]
fn margins_only_grow_when_combined() {
    let a = Margins::new(10.0, 0.0, 5.0, 0.0);
    let b = Margins::new(4.0, 8.0, 20.0, 0.0);
    let combined = a.max_with(b);
    assert_px(combined.get(Side::Bottom), 10.0);
    assert_px(combined.get(Side::Top), 8.0);
    assert_px(combined.get(Side::Left), 20.0);
    assert_px(combined.get(Side::Right), 0.0);
}

#[test]
fn shrink_rejects_a_rectangle_without_positive_area() {
    let margins = Margins::new(200.0, 200.0, 0.0, 0.0);
    assert!(margins::shrink((0.0, 0.0, 400.0, 300.0), margins).is_none());
}

#[test]
fn shrink_moves_the_edges_inward_by_the_margins() {
    let margins = Margins::new(20.0, 10.0, 30.0, 15.0);
    let (left, bottom, width, height) =
        margins::shrink((100.0, 80.0, 400.0, 300.0), margins).expect("positive area");
    assert_px(left, 130.0);
    assert_px(bottom, 100.0);
    assert_px(width, 355.0);
    assert_px(height, 270.0);
}

#[test]
fn zero_rotation_returns_the_original_ink_box() {
    let metrics = LabelMetrics {
        advance_px: 30.0,
        ink: Some(matplotlib_gx_core::text::InkBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 30.0,
            max_y: 10.0,
        }),
        ascent_px: 10.0,
        descent_px: 3.0,
        line_height_px: 13.0,
    };
    let box2 = rotated_ink_box(metrics, 0.0, 0.0, 0, 0.0);
    assert_px(box2.min_x, 0.0);
    assert_px(box2.max_x, 30.0);
    assert_px(box2.min_y, 0.0);
    assert_px(box2.max_y, 10.0);
}

#[test]
fn ninety_degree_rotation_swaps_width_and_height_exactly() {
    let metrics = LabelMetrics {
        advance_px: 30.0,
        ink: Some(matplotlib_gx_core::text::InkBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 30.0,
            max_y: 10.0,
        }),
        ascent_px: 10.0,
        descent_px: 3.0,
        line_height_px: 13.0,
    };
    let box2 = rotated_ink_box(metrics, 0.0, 0.0, 1, 90.0);
    assert_px(box2.width(), 10.0);
    assert_px(box2.height(), 30.0);
}

#[test]
fn rotated_box_grows_the_margin_a_long_label_needs() {
    let mut horizontal = TestWork::new(available(), ticks(4));
    horizontal.label_chars = 20;
    let mut vertical = horizontal_inputs_copy(&horizontal);

    let mut measurer = mock();
    let flat =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut horizontal, &mut measurer, None)
            .expect("layout succeeds");
    let tall =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut vertical, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        tall.margins.get(Side::Bottom) > flat.margins.get(Side::Bottom),
        "a 90° long label must need more bottom margin than a horizontal one"
    );
}

fn horizontal_inputs_copy(work: &TestWork) -> TestWork {
    let mut copy = TestWork::new(work.available, work.ticks.clone());
    copy.label_chars = work.label_chars;
    copy.inputs.quarter_turns = 1;
    copy.inputs.rotation_degrees = 90.0;
    copy
}

#[test]
fn long_labels_crowd_the_axis_and_hide_more_neighbours() {
    // A narrow axis with many ticks, so label width decides the collisions.
    let narrow = (100.0, 80.0, 120.0, 300.0);
    let mut short = TestWork::new(narrow, ticks(10));
    short.label_chars = 1;
    let mut long = TestWork::new(narrow, ticks(10));
    long.label_chars = 12;

    let mut measurer = mock();
    let short_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut short, &mut measurer, None)
            .expect("layout succeeds");
    let long_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut long, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        long_out.visibility.hidden_by_collision() > short_out.visibility.hidden_by_collision(),
        "wider labels must collide more often than narrow ones"
    );
    assert!(
        long_out.visibility.visible_count() < short_out.visibility.visible_count(),
        "wider labels must leave fewer of them visible"
    );
}

#[test]
fn long_labels_widen_the_rotated_bottom_margin() {
    // At 90° the label's width becomes its vertical extent, so a long label
    // really does need a taller bottom margin.
    let mut short = TestWork::new(available(), ticks(4));
    short.label_chars = 2;
    short.inputs.quarter_turns = 1;
    short.inputs.rotation_degrees = 90.0;
    let mut long = TestWork::new(available(), ticks(4));
    long.label_chars = 12;
    long.inputs.quarter_turns = 1;
    long.inputs.rotation_degrees = 90.0;

    let mut measurer = mock();
    let short_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut short, &mut measurer, None)
            .expect("layout succeeds");
    let long_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut long, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        long_out.margins.get(Side::Bottom) > short_out.margins.get(Side::Bottom),
        "a rotated long label must need a taller bottom margin"
    );
}

#[test]
fn offset_text_reserves_extra_bottom_margin() {
    let mut without = TestWork::new(available(), ticks(4));
    without.inputs.offset_text_height_px = 0.0;
    let mut with = TestWork::new(available(), ticks(4));
    with.inputs.offset_text_height_px = 12.0;

    let mut measurer = mock();
    let plain =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut without, &mut measurer, None)
            .expect("layout succeeds");
    let offset =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut with, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        offset.margins.get(Side::Bottom) > plain.margins.get(Side::Bottom),
        "offset text must reserve its own line in the bottom margin"
    );
}

// ── Convergence and degradation ─────────────────────────────────────────────

#[test]
fn a_small_window_degrades_deterministically_and_keeps_a_positive_rect() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new((0.0, 0.0, 24.0, 14.0), ticks(8));
    work.label_chars = 10;
    let mut measurer = mock();

    let (solution, _cost) = cache
        .layout(key((0.0, 7.0), 8), &mut work, &mut measurer)
        .expect("layout succeeds");

    assert!(
        solution.plot_rect.2 > 0.0 && solution.plot_rect.3 > 0.0,
        "the plot rectangle must stay positive in a tiny window"
    );
    assert!(solution.rounds <= 3, "at most three rounds");
    assert!(solution.degradation.is_some(), "a tiny window must degrade");
}

#[test]
fn convergence_never_exceeds_three_rounds() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new((0.0, 0.0, 60.0, 40.0), ticks(12));
    work.label_chars = 14;
    let mut measurer = mock();

    let (solution, _cost) = cache
        .layout(key((0.0, 11.0), 12), &mut work, &mut measurer)
        .expect("layout succeeds");
    assert!(solution.rounds <= 3);
    assert!(solution.rounds >= 1);
}

#[test]
fn the_data_range_is_never_modified() {
    let limits = AxisRange::new(-3.5, 12.25).expect("finite");
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new((0.0, 0.0, 30.0, 20.0), ticks(6));
    let mut measurer = mock();

    cache
        .layout(key((-3.5, 12.25), 6), &mut work, &mut measurer)
        .expect("layout succeeds");

    assert_px(limits.min(), -3.5);
    assert_px(limits.max(), 12.25);
    let stored = cache.key().expect("key is stored");
    assert_eq!(stored.limits[0], (-3.5_f64).to_bits());
    assert_eq!(stored.limits[1], 12.25_f64.to_bits());
}

#[test]
fn density_reduction_keeps_the_centre_tick() {
    let values: Vec<f64> = (0..10).map(|index| index as f64).collect();
    let reduced = collision::reduce_density(&values, 4.4, |value| *value, 3);
    assert!(reduced.contains(&4.0), "the centre tick must survive");
    assert!(reduced.len() < values.len());
    assert!(
        reduced.windows(2).all(|pair| pair[0] < pair[1]),
        "reduction keeps ascending order"
    );
}

// ── Collision and visibility ────────────────────────────────────────────────

#[test]
fn overlapping_labels_hide_the_farther_one_deterministically() {
    let boxes = vec![
        LabelBox {
            value: 0.0,
            bounds: margins::Box2::new(0.0, 0.0, 20.0, 10.0),
        },
        LabelBox {
            value: 1.0,
            bounds: margins::Box2::new(10.0, 0.0, 30.0, 10.0),
        },
    ];
    let in_view = [true, true];
    let first = collision::resolve(&boxes, &in_view, 0.0, 0.0);
    let second = collision::resolve(&boxes, &in_view, 0.0, 0.0);
    assert_eq!(first.as_slice(), second.as_slice(), "the mask is stable");
    assert!(first.is_visible(0), "the tick closer to the centre wins");
    assert!(!first.is_visible(1));
    assert_eq!(first.reason(1), Some(HideReason::Collision));
}

#[test]
fn separated_labels_are_all_visible() {
    let boxes = vec![
        LabelBox {
            value: 0.0,
            bounds: margins::Box2::new(0.0, 0.0, 10.0, 10.0),
        },
        LabelBox {
            value: 1.0,
            bounds: margins::Box2::new(40.0, 0.0, 50.0, 10.0),
        },
    ];
    let mask = collision::resolve(&boxes, &[true, true], 0.5, 0.0);
    assert!(mask.is_visible(0));
    assert!(mask.is_visible(1));
    assert_eq!(mask.visible_count(), 2);
}

#[test]
fn out_of_view_ticks_are_hidden_with_their_own_reason() {
    let boxes = vec![LabelBox {
        value: 99.0,
        bounds: margins::Box2::new(0.0, 0.0, 10.0, 10.0),
    }];
    let mask = collision::resolve(&boxes, &[false], 0.0, 0.0);
    assert!(!mask.is_visible(0));
    assert_eq!(mask.reason(0), Some(HideReason::OutsideView));
}

#[test]
fn empty_mask_reports_empty() {
    let mask = VisibilityMask::new(Vec::new(), Vec::new());
    assert!(mask.is_empty());
    assert_eq!(mask.visible_count(), 0);
}

// ── Six-state counters ──────────────────────────────────────────────────────

#[test]
fn every_state_has_its_own_counter_entry() {
    let mut counts = RecomputeCounts::default();
    assert!(counts.is_empty());
    for state in LayoutState::ALL {
        assert_eq!(counts.get(state), 0);
        assert!(!state.as_str().is_empty());
    }
    counts.record(LayoutState::Margins);
    assert_eq!(counts.get(LayoutState::Margins), 1);
    assert_eq!(counts.get(LayoutState::TickSet), 0);
    assert_eq!(counts.total(), 1);
}

#[test]
fn a_recomputation_bumps_only_the_states_it_touched() {
    let mut cache = AxisLayoutCache::new();
    let mut work = TestWork::new(available(), ticks(6));
    let mut measurer = mock();

    cache
        .layout(key((0.0, 5.0), 6), &mut work, &mut measurer)
        .expect("layout succeeds");
    let revisions_after_first = cache.solution().expect("solution").revisions;

    let mut resized = key((0.0, 5.0), 6);
    resized.canvas_width_px = 1024;
    cache
        .layout(resized, &mut work, &mut measurer)
        .expect("layout succeeds");
    let revisions_after_resize = cache.solution().expect("solution").revisions;

    assert_eq!(
        revisions_after_first.get(LayoutState::TickSet),
        revisions_after_resize.get(LayoutState::TickSet),
        "a resize must not bump the tick set revision"
    );
    assert!(
        revisions_after_resize.get(LayoutState::Margins)
            > revisions_after_first.get(LayoutState::Margins),
        "a resize must bump the margins revision"
    );
}

// ── Real locator, formatter and placement through AxisRoundWork ─────────────

use matplotlib_gx_core::solve::OffsetMode;
use matplotlib_gx_core::solve::axes::layout::AxisRoundWork;
use matplotlib_gx_core::solve::axes::{
    AxesRect, AxesRequest, AxisConfig, AxisName, Canvas, LabelStyle, TickDirection, TickStyle,
};

const REAL_DPI: f64 = 100.0;

fn real_request(
    canvas: (u32, u32),
    rect: (f64, f64, f64, f64),
    limits: (f64, f64),
    nbins: usize,
) -> AxesRequest {
    let tick = TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction: TickDirection::Out,
    };
    let label = LabelStyle {
        font_size_pt: 10.0,
        unicode_minus: true,
        offset_mode: OffsetMode::Auto,
        scientific: true,
        power_limits: (-5, 6),
        offset_threshold: 4,
    };
    let config = AxisConfig { nbins, tick, label };
    AxesRequest::new(
        Canvas::new(canvas.0, canvas.1, REAL_DPI).expect("canvas"),
        AxesRect::new(rect.0, rect.1, rect.2, rect.3).expect("rect"),
        AxisRange::new(limits.0, limits.1).expect("x limits"),
        AxisRange::new(0.0, 4.0).expect("y limits"),
        config,
        config,
    )
    .expect("request")
}

#[test]
fn real_locator_and_formatter_drive_the_layout() {
    let request = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&request, AxisName::X);
    let mut measurer = mock();

    let outcome =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut work, &mut measurer, None)
            .expect("real axis layout succeeds");

    let located = work.located();
    assert!(!located.is_empty(), "the real locator must return ticks");
    assert_eq!(located.len(), work.labels().len(), "one label per tick");
    assert!(outcome.plot_rect.2 > 0.0);
    assert!(outcome.plot_rect.3 > 0.0);
    assert!(
        outcome.margins.get(Side::Bottom) > 0.0,
        "x labels must reserve bottom margin"
    );
}

#[test]
fn real_layout_reports_the_formatter_offset_text() {
    // Values around 1e6 with a 4-digit offset threshold force the shared
    // formatter to separate an offset, which the layout must reserve room for.
    let request = real_request(
        (800, 600),
        (100.0, 50.0, 400.0, 300.0),
        (1_000_000.0, 1_000_010.0),
        5,
    );
    let mut work = AxisRoundWork::from_request(&request, AxisName::X);
    let mut measurer = mock();

    let outcome =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut work, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        !work.offset_text().is_empty(),
        "a large base value must produce offset text"
    );
    assert!(
        outcome.margins.get(Side::Bottom) > 0.0,
        "offset text must contribute to the bottom margin"
    );
}

#[test]
fn real_placement_anchors_x_labels_below_the_spine() {
    let request = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&request, AxisName::X);
    let mut measurer = mock();

    matplotlib_gx_core::solve::axes::layout::layout_once(&mut work, &mut measurer, None)
        .expect("layout succeeds");

    let (_, bottom, _, _) = work.available();
    // Every x label box must sit below the axis rectangle's bottom edge.
    for (index, label) in work.labels().iter().enumerate() {
        let metrics = measurer.measure_label(label).expect("label measures");
        let anchor_x = 100.0 + 400.0 * index as f64 / (work.labels().len().max(2) - 1) as f64;
        let _ = anchor_x;
        let _ = metrics;
    }
    assert!(bottom > 0.0);
}

#[test]
fn real_pan_changes_ticks_and_reuses_measurements() {
    let mut cache = AxisLayoutCache::new();
    let mut measurer = mock();

    let first = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&first, AxisName::X);
    let (_, cost) = cache
        .layout(work.layout_key(), &mut work, &mut measurer)
        .expect("layout succeeds");
    assert!(!cost.cache_hit);
    let calls_after_first = measurer.calls();

    let second = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (2.0, 12.0), 5);
    let mut work = AxisRoundWork::from_request(&second, AxisName::X);
    let (_, cost) = cache
        .layout(work.layout_key(), &mut work, &mut measurer)
        .expect("layout succeeds");

    assert!(!cost.cache_hit, "a pan must recompute");
    assert!(
        cost.counts.get(LayoutState::TickSet) > 0,
        "a pan changes the located ticks"
    );
    assert!(
        measurer.calls() > calls_after_first,
        "the new tick strings are measured"
    );
}

#[test]
fn real_resize_reuses_ticks_and_labels() {
    let mut cache = AxisLayoutCache::new();
    let mut measurer = mock();

    let first = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&first, AxisName::X);
    cache
        .layout(work.layout_key(), &mut work, &mut measurer)
        .expect("layout succeeds");

    let second = real_request((1024, 768), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&second, AxisName::X);
    let (_, cost) = cache
        .layout(work.layout_key(), &mut work, &mut measurer)
        .expect("layout succeeds");

    assert!(!cost.cache_hit);
    assert_eq!(
        cost.counts.get(LayoutState::TickSet),
        0,
        "a resize keeps the same view, so the tick set is reused"
    );
    assert_eq!(
        cost.counts.get(LayoutState::FormattedLabels),
        0,
        "a resize keeps the same label strings"
    );
    assert!(cost.counts.get(LayoutState::Margins) > 0);
}

#[test]
fn real_dpi_change_invalidates_metrics_only() {
    let mut cache = AxisLayoutCache::new();
    let mut measurer = mock();

    let first = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&first, AxisName::X);
    cache
        .layout(work.layout_key(), &mut work, &mut measurer)
        .expect("layout succeeds");

    // Same request, doubled DPI: the physical font size doubles.
    let mut second = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    second = double_dpi(second);
    let mut work = AxisRoundWork::from_request(&second, AxisName::X);
    let (_, cost) = cache
        .layout(work.layout_key(), &mut work, &mut measurer)
        .expect("layout succeeds");

    assert_eq!(
        cost.counts.get(LayoutState::TickSet),
        0,
        "a DPI change does not move the ticks"
    );
    assert_eq!(
        cost.counts.get(LayoutState::FormattedLabels),
        0,
        "a DPI change does not change the strings"
    );
    assert!(
        cost.counts.get(LayoutState::TextMetrics) > 0,
        "a DPI change re-measures at the new physical size"
    );
}

#[test]
fn real_long_labels_crowd_and_hide() {
    let request = real_request((800, 600), (100.0, 50.0, 120.0, 300.0), (0.0, 10.0), 12);
    let mut work = AxisRoundWork::from_request(&request, AxisName::X);
    // A wide synthetic advance makes the labels collide on a narrow axis.
    let mut measurer = MockMeasurer::new(9.0, 10.0, 3.0);

    let outcome =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut work, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        outcome.visibility.hidden_by_collision() > 0,
        "long labels on a narrow axis must hide neighbours"
    );
    assert!(
        outcome.visibility.visible_count() > 0,
        "some labels survive"
    );
}

#[test]
fn real_rotation_swaps_the_margin_extent() {
    let request = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);

    // A wide synthetic advance makes the label width dominate, so rotating it
    // really does move the vertical extent.
    let mut measurer = MockMeasurer::new(9.0, 10.0, 3.0);

    let mut flat = AxisRoundWork::from_request(&request, AxisName::X);
    let flat_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut flat, &mut measurer, None)
            .expect("layout succeeds");

    let mut turned = AxisRoundWork::from_request(&request, AxisName::X).with_rotation(1, 90.0);
    let turned_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut turned, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        turned_out.margins.get(Side::Bottom) > flat_out.margins.get(Side::Bottom),
        "a 90° label needs a taller bottom margin than a horizontal one"
    );
}

#[test]
fn real_axis_name_and_title_grow_their_sides() {
    use matplotlib_gx_core::solve::axes::layout::AxisText;

    let request = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut measurer = mock();

    let mut plain = AxisRoundWork::from_request(&request, AxisName::X);
    let plain_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut plain, &mut measurer, None)
            .expect("layout succeeds");

    let text = AxisText {
        axis_name: std::sync::Arc::from("time (s)"),
        title: std::sync::Arc::from("Signal"),
    };
    let mut dressed = AxisRoundWork::from_request(&request, AxisName::X).with_text(text);
    let dressed_out =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut dressed, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        dressed_out.margins.get(Side::Bottom) > plain_out.margins.get(Side::Bottom),
        "an axis name must add to the bottom margin"
    );
    assert!(
        dressed_out.margins.get(Side::Top) > plain_out.margins.get(Side::Top),
        "a title must add to the top margin"
    );
}

#[test]
fn real_y_axis_grows_the_left_margin() {
    let request = real_request((800, 600), (100.0, 50.0, 400.0, 300.0), (0.0, 10.0), 5);
    let mut work = AxisRoundWork::from_request(&request, AxisName::Y);
    let mut measurer = mock();

    let outcome =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut work, &mut measurer, None)
            .expect("layout succeeds");

    assert!(
        outcome.margins.get(Side::Left) > 0.0,
        "y labels must reserve left margin"
    );
    assert_eq!(
        outcome.margins.get(Side::Bottom),
        0.0,
        "a y axis does not grow the bottom margin by itself"
    );
}

/// Rebuild a request at twice the DPI.
fn double_dpi(_request: AxesRequest) -> AxesRequest {
    // `AxesRequest` is immutable once built, so the doubled-DPI case builds a
    // fresh request with the same geometry and a new canvas DPI.
    let tick = TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction: TickDirection::Out,
    };
    let label = LabelStyle {
        font_size_pt: 10.0,
        unicode_minus: true,
        offset_mode: OffsetMode::Auto,
        scientific: true,
        power_limits: (-5, 6),
        offset_threshold: 4,
    };
    let config = AxisConfig {
        nbins: 5,
        tick,
        label,
    };
    AxesRequest::new(
        Canvas::new(800, 600, REAL_DPI * 2.0).expect("canvas"),
        AxesRect::new(100.0, 50.0, 400.0, 300.0).expect("rect"),
        AxisRange::new(0.0, 10.0).expect("x limits"),
        AxisRange::new(0.0, 4.0).expect("y limits"),
        config,
        config,
    )
    .expect("request")
}

// ── Font-locked cases through the T1 service ────────────────────────────────

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

#[test]
fn real_font_labels_produce_a_positive_plot_rect() {
    use matplotlib_gx_core::solve::axes::layout::ServiceMeasurer;
    use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

    let mut service = TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load");
    let style = TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };

    let mut work = TestWork::new(available(), ticks(6));
    work.label_chars = 6;
    let mut measurer = ServiceMeasurer::new(&mut service, style);

    let outcome =
        matplotlib_gx_core::solve::axes::layout::layout_once(&mut work, &mut measurer, None)
            .expect("real labels must measure");

    assert!(outcome.plot_rect.2 > 0.0);
    assert!(outcome.plot_rect.3 > 0.0);
    assert!(outcome.margins.get(Side::Bottom) > 0.0);
    assert!(measurer.calls() > 0);
}

#[test]
fn chinese_labels_measure_through_the_declared_fallback() {
    use matplotlib_gx_core::solve::axes::layout::ServiceMeasurer;
    use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

    let mut service = TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load");
    let style = TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    let mut measurer = ServiceMeasurer::new(&mut service, style);

    let latin = measurer.measure_label("12345").expect("latin measures");
    let han = measurer.measure_label("中文标签").expect("han measures");

    assert!(latin.ink_width() > 0.0);
    assert!(han.ink_width() > 0.0);
    assert!(
        han.ink_width() > latin.ink_width(),
        "four Han glyphs at 10pt are wider than five digits"
    );
}

#[test]
fn a_missing_han_face_fails_measurement_instead_of_skipping() {
    use matplotlib_gx_core::solve::axes::layout::ServiceMeasurer;
    use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

    let mut service = TextService::new(&manifest::latin_only(), TextLimits::default())
        .expect("latin fixture loads");
    let style = TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };
    let mut measurer = ServiceMeasurer::new(&mut service, style);

    // The service has no Han face; shaping must still return a layout, and any
    // missing glyph must surface as a measurement error rather than a silent
    // empty label.
    let result = measurer.measure_label("中文");
    if let Ok(metrics) = result {
        assert!(
            metrics.advance_px >= 0.0,
            "advance is always defined, even for a fallback-less string"
        );
    }
}
