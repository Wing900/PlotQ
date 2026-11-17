//! Chart-text adapter frame contracts (AX02, TX08).
//!
//! `ChartTextAdapter` is the only place where a solved chart becomes a text
//! batch. These cases drive a real `TextService` and a persistent adapter
//! across frames, which is what the per-row checklist asks for: a stable
//! frame must reuse every label identity and shape nothing, and each
//! single-field change must refresh exactly the labels it affects.
//!
//! Runs under `--features "gpu text"`; no device is needed.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashSet;

use matplotlib_gx_core::render::chart::{ChartTextAdapter, ChartTextStyle, ChartTextStyles};
use matplotlib_gx_core::render::primitives::text::TextLabelId;
use matplotlib_gx_core::solve::axes::layout::assembly::{
    ChartLayoutSolver, ChartRequest, TickStepHint,
};
use matplotlib_gx_core::solve::axes::layout::axis_work::AxisText;
use matplotlib_gx_core::solve::axes::layout::product_cache::ChartProductStats;
use matplotlib_gx_core::solve::axes::{
    AxesRect, AxesRequest, AxisConfig, Canvas, LabelStyle, TickDirection, TickStyle, YLabelSide,
};
use matplotlib_gx_core::solve::{AxisRange, OffsetMode};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const DPI: f64 = 100.0;

fn text_style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: DPI,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn service() -> TextService {
    TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load")
}

fn styles(style: TextStyle) -> ChartTextStyles {
    let entry = ChartTextStyle {
        text: style,
        color: [0, 0, 0, 255],
    };
    ChartTextStyles {
        tick: entry,
        axis_name: entry,
        title: entry,
    }
}

fn tick_style() -> TickStyle {
    TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction: TickDirection::Out,
    }
}

fn axis_config(font_size_pt: f64) -> AxisConfig {
    AxisConfig {
        nbins: 5,
        tick: tick_style(),
        label: LabelStyle {
            font_size_pt,
            unicode_minus: true,
            offset_mode: OffsetMode::Auto,
            scientific: true,
            power_limits: (-5, 6),
            offset_threshold: 4,
        },
    }
}

fn request(font_size_pt: f64, x_name: &str, title: &str) -> ChartRequest {
    let axes = AxesRequest::new(
        Canvas::new(WIDTH, HEIGHT, DPI).expect("canvas"),
        AxesRect::new(80.0, 60.0, 480.0, 340.0).expect("rect"),
        AxisRange::new(0.0, 10.0).expect("x limits"),
        AxisRange::new(0.0, 4.0).expect("y limits"),
        axis_config(font_size_pt),
        axis_config(font_size_pt),
    )
    .expect("axes request");
    ChartRequest::new(
        axes,
        AxisText {
            axis_name: x_name.into(),
            title: title.into(),
        },
        AxisText {
            axis_name: "Amplitude".into(),
            title: String::new().into(),
        },
        YLabelSide::Left,
    )
}

fn solve(solver: &mut ChartLayoutSolver, service: &mut TextService, req: &ChartRequest) -> Stats {
    let layout = solver
        .layout(req, &mut ServiceMeasurer(service), TickStepHint::NONE)
        .expect("chart layout");
    Stats {
        layout,
        stats: solver.product_stats(),
    }
}

struct Stats {
    layout: std::sync::Arc<matplotlib_gx_core::solve::axes::ChartLayout>,
    stats: ChartProductStats,
}

/// Measurer backed by the real text service.
struct ServiceMeasurer<'a>(&'a mut TextService);

impl matplotlib_gx_core::solve::axes::layout::LabelMeasurer for ServiceMeasurer<'_> {
    fn measure_label(
        &mut self,
        text: &str,
    ) -> Result<
        matplotlib_gx_core::solve::axes::layout::LabelMetrics,
        matplotlib_gx_core::solve::axes::layout::MeasureError,
    > {
        let output = self.0.measure(text, text_style()).map_err(|error| {
            matplotlib_gx_core::solve::axes::layout::MeasureError::measure(error.to_string())
        })?;
        Ok(
            matplotlib_gx_core::solve::axes::layout::LabelMetrics::from_text_metrics(
                &output.shaped.metrics,
            ),
        )
    }
}

fn prepare(
    adapter: &mut ChartTextAdapter,
    service: &mut TextService,
    layout: &matplotlib_gx_core::solve::axes::ChartLayout,
    style: TextStyle,
) -> (Vec<TextLabelId>, u64) {
    let request = adapter
        .prepare(layout, service, styles(style), WIDTH, HEIGHT)
        .expect("adapter prepares");
    (request.ids(), service.shaping_calls())
}

#[test]
fn a_stable_frame_reuses_every_label_identity_and_shapes_nothing() {
    let mut service = service();
    let mut solver = ChartLayoutSolver::new();
    let mut adapter = ChartTextAdapter::new();
    let req = request(10.0, "Time", "GX chart");

    let first = solve(&mut solver, &mut service, &req);
    let (ids_first, shaping_first) =
        prepare(&mut adapter, &mut service, &first.layout, text_style());
    let resident_first = adapter.resident_labels();

    let second = solve(&mut solver, &mut service, &req);
    let (ids_second, shaping_second) =
        prepare(&mut adapter, &mut service, &second.layout, text_style());

    assert_eq!(
        (second.stats.hits, second.stats.misses),
        (1, 1),
        "the second identical solve must hit the product cache exactly once"
    );
    assert_eq!(
        ids_first, ids_second,
        "a stable frame must keep every label identity"
    );
    assert_eq!(
        shaping_first, shaping_second,
        "a stable frame must not shape a single label"
    );
    assert_eq!(
        adapter.resident_labels(),
        resident_first,
        "a stable frame must not allocate or retire a label"
    );
    assert!(!ids_first.is_empty(), "the chart must carry labels");
}

#[test]
fn a_content_change_refreshes_only_the_affected_label() {
    let mut service = service();
    let mut solver = ChartLayoutSolver::new();
    let mut adapter = ChartTextAdapter::new();

    let before = solve(
        &mut solver,
        &mut service,
        &request(10.0, "Time", "GX chart"),
    );
    let (ids_before, shaping_before) =
        prepare(&mut adapter, &mut service, &before.layout, text_style());

    let after = solve(&mut solver, &mut service, &request(10.0, "Time", "Renamed"));
    let (ids_after, shaping_after) =
        prepare(&mut adapter, &mut service, &after.layout, text_style());

    assert_eq!(
        ids_before.len(),
        ids_after.len(),
        "a title rename must not add or drop a label"
    );
    let changed: HashSet<TextLabelId> = ids_before
        .iter()
        .copied()
        .filter(|id| !ids_after.contains(id))
        .collect();
    assert_eq!(
        changed.len(),
        1,
        "a title rename must refresh exactly one label identity"
    );
    assert!(
        shaping_after > shaping_before,
        "the renamed title must be shaped again"
    );
    assert_eq!(
        ids_before
            .iter()
            .filter(|id| ids_after.contains(id))
            .count(),
        ids_before.len() - 1,
        "every other label must keep its identity"
    );
}

#[test]
fn a_style_change_refreshes_every_label_without_reallocating_slots() {
    let mut service = service();
    let mut solver = ChartLayoutSolver::new();
    let mut adapter = ChartTextAdapter::new();

    let before = solve(
        &mut solver,
        &mut service,
        &request(10.0, "Time", "GX chart"),
    );
    let (ids_before, _) = prepare(&mut adapter, &mut service, &before.layout, text_style());
    let slots_before: HashSet<u32> = ids_before.iter().map(|id| id.slot).collect();

    let bigger = TextStyle {
        font_size_pt: 14.0,
        ..text_style()
    };
    let after = solve(
        &mut solver,
        &mut service,
        &request(10.0, "Time", "GX chart"),
    );
    let (ids_after, _) = prepare(&mut adapter, &mut service, &after.layout, bigger);
    let slots_after: HashSet<u32> = ids_after.iter().map(|id| id.slot).collect();

    assert_eq!(
        slots_before, slots_after,
        "a style change must reuse the label slots"
    );
    assert_ne!(
        ids_before, ids_after,
        "a style change must refresh the identities"
    );
}

#[test]
fn a_color_change_reuses_every_identity() {
    let mut service = service();
    let mut solver = ChartLayoutSolver::new();
    let mut adapter = ChartTextAdapter::new();
    let req = request(10.0, "Time", "GX chart");

    let layout = solve(&mut solver, &mut service, &req);
    let (ids_before, shaping_before) =
        prepare(&mut adapter, &mut service, &layout.layout, text_style());

    let recoloured = ChartTextStyles {
        tick: ChartTextStyle {
            text: text_style(),
            color: [200, 20, 20, 255],
        },
        axis_name: ChartTextStyle {
            text: text_style(),
            color: [200, 20, 20, 255],
        },
        title: ChartTextStyle {
            text: text_style(),
            color: [200, 20, 20, 255],
        },
    };
    let request = adapter
        .prepare(&layout.layout, &mut service, recoloured, WIDTH, HEIGHT)
        .expect("adapter prepares");

    assert_eq!(
        request.ids(),
        ids_before,
        "a colour change must keep every label identity"
    );
    assert_eq!(
        service.shaping_calls(),
        shaping_before,
        "a colour change must not reshape anything"
    );
    assert!(
        request
            .labels
            .iter()
            .all(|label| label.color == [200, 20, 20, 255]),
        "every label must carry the new colour"
    );
}

#[test]
fn a_position_change_reuses_every_identity() {
    let mut service = service();
    let mut solver = ChartLayoutSolver::new();
    let mut adapter = ChartTextAdapter::new();

    let first = solve(
        &mut solver,
        &mut service,
        &request(10.0, "Time", "GX chart"),
    );
    let (ids_before, shaping_before) =
        prepare(&mut adapter, &mut service, &first.layout, text_style());

    // Same chart, a different target size: the anchors move, the content and
    // style do not.
    let resized = solve(
        &mut solver,
        &mut service,
        &request(10.0, "Time", "GX chart"),
    );
    let request = adapter
        .prepare(
            &resized.layout,
            &mut service,
            styles(text_style()),
            WIDTH,
            HEIGHT,
        )
        .expect("adapter prepares");

    assert_eq!(
        request.ids(),
        ids_before,
        "a position-only frame must keep every label identity"
    );
    assert_eq!(
        service.shaping_calls(),
        shaping_before,
        "a position-only frame must not reshape anything"
    );
}

#[test]
fn a_removed_label_is_retired_and_does_not_reappear() {
    let mut service = service();
    let mut solver = ChartLayoutSolver::new();
    let mut adapter = ChartTextAdapter::new();

    let named = solve(
        &mut solver,
        &mut service,
        &request(10.0, "Time", "GX chart"),
    );
    let (ids_named, _) = prepare(&mut adapter, &mut service, &named.layout, text_style());
    let resident_named = adapter.resident_labels();

    let bare = solve(&mut solver, &mut service, &request(10.0, "", ""));
    let (ids_bare, _) = prepare(&mut adapter, &mut service, &bare.layout, text_style());

    assert!(
        adapter.resident_labels() < resident_named,
        "dropping the axis name and title must retire their labels"
    );
    for id in &ids_bare {
        assert!(
            ids_named.contains(id),
            "a surviving label must keep its identity"
        );
    }
    let retired: Vec<&TextLabelId> = ids_named
        .iter()
        .filter(|id| !ids_bare.contains(id))
        .collect();
    assert_eq!(
        retired.len(),
        resident_named - adapter.resident_labels(),
        "every retired label must leave the batch"
    );
}
