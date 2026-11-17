//! C05 linear Axes assembly contracts.
//!
//! Source only. The workspace Cargo manifest does not register this file yet;
//! every case here is unrun until the integration owner authorizes execution.
//!
//! Contract under test:
//! - Inputs are point-space styles plus a physical-pixel canvas/rectangle and
//!   finite nonzero linear limits; the request converts points to pixels once.
//! - The output is display data only: four spines, bottom/left major tick
//!   segments, label strings, label anchors with alignment, offset text.
//! - Reversed limits keep caller order; located ticks stay ascending and are
//!   marked drawn or undrawn, never deleted or clamped.
//! - Tick direction changes both the mark and the label pad.
//! - Non-square canvases scale each axis independently.
use matplotlib_gx_core::solve::axes::{
    AxesError, AxesRect, AxesRequest, AxesSolution, AxisConfig, AxisName, Canvas, HorizontalAlign,
    LabelStyle, SpineSide, TickDirection, TickGeometry, TickSolution, TickStyle, VerticalAlign,
    solve_axes,
};
use matplotlib_gx_core::solve::{AxisError, AxisRange, MAX_TICKS, OffsetMode};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const DPI: f64 = 100.0;
/// 3.5 pt at 100 dpi, the Matplotlib default tick length and pad.
const TICK_PX: f64 = 350.0 / 72.0;
/// 0.8 pt at 100 dpi, the Matplotlib default tick width.
const WIDTH_PX: f64 = 80.0 / 72.0;
/// 10 pt at 100 dpi.
const FONT_PX: f64 = 1000.0 / 72.0;

fn tick_style(direction: TickDirection) -> TickStyle {
    TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction,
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

fn axis_config(nbins: usize, direction: TickDirection) -> AxisConfig {
    AxisConfig {
        nbins,
        tick: tick_style(direction),
        label: label_style(),
    }
}

fn default_request(direction: TickDirection) -> Result<AxesRequest, AxesError> {
    AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        axis_config(5, direction),
        axis_config(4, direction),
    )
}

fn solve(request: &AxesRequest) -> Result<AxesSolution, Box<dyn std::error::Error>> {
    Ok(solve_axes(request)?)
}

fn request_with_limits(
    x_limits: AxisRange,
    y_limits: AxisRange,
    x_nbins: usize,
    y_nbins: usize,
    direction: TickDirection,
    dpi: f64,
) -> Result<AxesRequest, AxesError> {
    AxesRequest::new(
        Canvas::new(800, 600, dpi)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        x_limits,
        y_limits,
        axis_config(x_nbins, direction),
        axis_config(y_nbins, direction),
    )
}

fn request_with_label(label: LabelStyle) -> Result<AxesRequest, AxesError> {
    AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        AxisRange::new(1_000.0, 1_005.0)?,
        AxisRange::new(0.0, 4.0)?,
        AxisConfig {
            nbins: 5,
            tick: tick_style(TickDirection::Out),
            label,
        },
        axis_config(4, TickDirection::Out),
    )
}

fn tick(solution: &AxesSolution, axis: AxisName, index: usize) -> &TickSolution {
    let axis = match axis {
        AxisName::X => solution.x_axis(),
        AxisName::Y => solution.y_axis(),
    };
    &axis.ticks()[index]
}

fn geometry(tick: &TickSolution) -> Result<TickGeometry, Box<dyn std::error::Error>> {
    tick.geometry()
        .ok_or_else(|| format!("tick {} must carry geometry", tick.value()).into())
}

/// Compare display pixels with a tight relative tolerance.
fn assert_px(actual: f64, expected: f64) {
    let tolerance = 1e-9 * expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected} px, got {actual} px"
    );
}

#[test]
fn out_ticks_sit_outside_the_bottom_and_left_spines() -> TestResult {
    let solution = solve(&default_request(TickDirection::Out)?)?;
    let rect = solution.bbox();
    assert_px(rect.left_px(), 100.0);
    assert_px(rect.bottom_px(), 50.0);
    assert_px(rect.right_px(), 500.0);
    assert_px(rect.top_px(), 350.0);
    assert_eq!(solution.x_limits().min(), 0.0);
    assert_eq!(solution.x_limits().max(), 10.0);
    assert_eq!(solution.y_limits().min(), 0.0);
    assert_eq!(solution.y_limits().max(), 4.0);

    let bottom = solution.spines().bottom();
    assert_eq!(bottom.side(), SpineSide::Bottom);
    assert_px(bottom.segment().start().x_px(), 100.0);
    assert_px(bottom.segment().start().y_px(), 50.0);
    assert_px(bottom.segment().end().x_px(), 500.0);
    assert_px(bottom.segment().end().y_px(), 50.0);
    assert_px(solution.spines().top().segment().start().y_px(), 350.0);
    assert_px(solution.spines().left().segment().start().x_px(), 100.0);
    assert_px(solution.spines().right().segment().start().x_px(), 500.0);
    assert_px(solution.spines().left().segment().end().y_px(), 350.0);

    let x_axis = solution.x_axis();
    let values: Vec<f64> = x_axis.ticks().iter().map(TickSolution::value).collect();
    assert_eq!(values, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    assert!(x_axis.ticks().iter().all(TickSolution::is_drawn));
    let labels: Vec<&str> = x_axis.ticks().iter().map(TickSolution::label).collect();
    assert_eq!(labels, vec!["0", "2", "4", "6", "8", "10"]);

    let second = geometry(tick(&solution, AxisName::X, 1))?;
    assert_px(second.segment().start().x_px(), 180.0);
    assert_px(second.segment().start().y_px(), 50.0);
    assert_px(second.segment().end().x_px(), 180.0);
    assert_px(second.segment().end().y_px(), 50.0 - TICK_PX);
    assert_px(second.label_anchor().x_px(), 180.0);
    assert_px(second.label_anchor().y_px(), 50.0 - 2.0 * TICK_PX);
    assert_eq!(second.horizontal_align(), HorizontalAlign::Center);
    assert_eq!(second.vertical_align(), VerticalAlign::Top);

    let y_axis = solution.y_axis();
    let y_values: Vec<f64> = y_axis.ticks().iter().map(TickSolution::value).collect();
    assert_eq!(y_values, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
    let y_tick = geometry(tick(&solution, AxisName::Y, 1))?;
    assert_px(y_tick.segment().start().x_px(), 100.0);
    assert_px(y_tick.segment().start().y_px(), 125.0);
    assert_px(y_tick.segment().end().x_px(), 100.0 - TICK_PX);
    assert_px(y_tick.segment().end().y_px(), 125.0);
    assert_px(y_tick.label_anchor().x_px(), 100.0 - 2.0 * TICK_PX);
    assert_px(y_tick.label_anchor().y_px(), 125.0);
    assert_eq!(y_tick.horizontal_align(), HorizontalAlign::Right);
    assert_eq!(y_tick.vertical_align(), VerticalAlign::CenterBaseline);

    assert_px(x_axis.tick_style().length_px(), TICK_PX);
    assert_px(x_axis.tick_style().width_px(), WIDTH_PX);
    assert_px(x_axis.tick_style().pad_px(), TICK_PX);
    assert_px(x_axis.label_style().font_size_px(), FONT_PX);
    Ok(())
}

#[test]
fn tick_direction_moves_the_mark_and_changes_the_label_pad() -> TestResult {
    let out_solution = solve(&default_request(TickDirection::Out)?)?;
    let in_solution = solve(&default_request(TickDirection::In)?)?;
    let inout_solution = solve(&default_request(TickDirection::InOut)?)?;

    let out = geometry(tick(&out_solution, AxisName::X, 0))?;
    let inward = geometry(tick(&in_solution, AxisName::X, 0))?;
    let both = geometry(tick(&inout_solution, AxisName::X, 0))?;

    assert_px(out.segment().end().y_px(), 50.0 - TICK_PX);
    assert_px(out.label_anchor().y_px(), 50.0 - 2.0 * TICK_PX);

    assert_px(inward.segment().start().y_px(), 50.0);
    assert_px(inward.segment().end().y_px(), 50.0 + TICK_PX);
    assert_px(inward.label_anchor().y_px(), 50.0 - TICK_PX);

    assert_px(both.segment().start().y_px(), 50.0 - TICK_PX / 2.0);
    assert_px(both.segment().end().y_px(), 50.0 + TICK_PX / 2.0);
    assert_px(both.label_anchor().y_px(), 50.0 - 1.5 * TICK_PX);

    let y_inout = geometry(tick(&inout_solution, AxisName::Y, 0))?;
    assert_px(y_inout.segment().start().x_px(), 100.0 - TICK_PX / 2.0);
    assert_px(y_inout.segment().end().x_px(), 100.0 + TICK_PX / 2.0);
    assert_px(y_inout.label_anchor().x_px(), 100.0 - 1.5 * TICK_PX);
    Ok(())
}

#[test]
fn reversed_limits_keep_caller_order_and_flip_tick_positions() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(10.0, 0.0)?,
        AxisRange::new(4.0, 0.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?;
    let solution = solve(&request)?;
    assert_eq!(solution.x_limits().min(), 10.0);
    assert_eq!(solution.x_limits().max(), 0.0);
    assert_eq!(solution.y_limits().min(), 4.0);
    assert_eq!(solution.y_limits().max(), 0.0);

    let x_axis = solution.x_axis();
    let values: Vec<f64> = x_axis.ticks().iter().map(TickSolution::value).collect();
    assert_eq!(values, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    assert!(x_axis.ticks().iter().all(TickSolution::is_drawn));

    let low = geometry(tick(&solution, AxisName::X, 0))?;
    let high = geometry(tick(&solution, AxisName::X, 5))?;
    assert_px(low.label_anchor().x_px(), 500.0);
    assert_px(high.label_anchor().x_px(), 100.0);
    assert_px(low.segment().start().x_px(), 500.0);

    let y_low = geometry(tick(&solution, AxisName::Y, 0))?;
    let y_high = geometry(tick(&solution, AxisName::Y, 4))?;
    assert_px(y_low.label_anchor().y_px(), 350.0);
    assert_px(y_high.label_anchor().y_px(), 50.0);

    let bottom = solution.spines().bottom().segment();
    assert_px(bottom.start().x_px(), 100.0);
    assert_px(bottom.end().x_px(), 500.0);
    let left = solution.spines().left().segment();
    assert_px(left.start().y_px(), 50.0);
    assert_px(left.end().y_px(), 350.0);
    Ok(())
}

#[test]
fn x_only_reversal_flips_x_and_leaves_y_intact() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(10.0, 0.0)?,
        AxisRange::new(0.0, 4.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?;
    let solution = solve(&request)?;
    assert_eq!(solution.x_limits().min(), 10.0);
    assert_eq!(solution.y_limits().min(), 0.0);

    let x_low = geometry(tick(&solution, AxisName::X, 0))?;
    let x_high = geometry(tick(&solution, AxisName::X, 5))?;
    assert_px(x_low.label_anchor().x_px(), 500.0);
    assert_px(x_high.label_anchor().x_px(), 100.0);

    let y_low = geometry(tick(&solution, AxisName::Y, 0))?;
    assert_px(y_low.label_anchor().y_px(), 50.0);
    Ok(())
}

#[test]
fn y_only_reversal_flips_y_and_leaves_x_intact() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(4.0, 0.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?;
    let solution = solve(&request)?;
    assert_eq!(solution.x_limits().min(), 0.0);
    assert_eq!(solution.y_limits().min(), 4.0);

    let y_low = geometry(tick(&solution, AxisName::Y, 0))?;
    let y_high = geometry(tick(&solution, AxisName::Y, 4))?;
    assert_px(y_low.label_anchor().y_px(), 350.0);
    assert_px(y_high.label_anchor().y_px(), 50.0);

    let x_low = geometry(tick(&solution, AxisName::X, 0))?;
    assert_px(x_low.label_anchor().x_px(), 100.0);
    Ok(())
}

#[test]
fn tick_anchors_track_the_transform_sign_under_reversal() -> TestResult {
    // The anchor must move with the transform, not against it: a tick value
    // nearer the caller's first limit sits nearer the start of the axis on
    // screen, whichever end that is.
    let straight = solve(&request_with_limits(
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?)?;
    let reversed = solve(&request_with_limits(
        AxisRange::new(10.0, 0.0)?,
        AxisRange::new(4.0, 0.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?)?;

    let first = tick(&straight, AxisName::X, 0);
    let last = tick(&straight, AxisName::X, 5);
    let first_on_screen = geometry(first)?.label_anchor().x_px();
    let last_on_screen = geometry(last)?.label_anchor().x_px();
    assert!(first_on_screen < last_on_screen);

    let first_reversed = geometry(tick(&reversed, AxisName::X, 0))?
        .label_anchor()
        .x_px();
    let last_reversed = geometry(tick(&reversed, AxisName::X, 5))?
        .label_anchor()
        .x_px();
    assert!(
        first_reversed > last_reversed,
        "reversing the limits must reverse the screen order of the same ticks"
    );
    // Mirroring the limits mirrors the axis: the value at one end lands where
    // the value at the other end used to be.
    assert_px(first_reversed, last_on_screen);
    assert_px(last_reversed, first_on_screen);
    Ok(())
}

#[test]
fn out_of_view_ticks_are_marked_undrawn_and_never_clamped() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(0.3, 9.7)?,
        AxisRange::new(0.0, 4.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?;
    let solution = solve(&request)?;
    let x_axis = solution.x_axis();
    let values: Vec<f64> = x_axis.ticks().iter().map(TickSolution::value).collect();
    assert_eq!(values, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);

    let drawn: Vec<bool> = x_axis.ticks().iter().map(TickSolution::is_drawn).collect();
    assert_eq!(drawn, vec![false, true, true, true, true, false]);

    assert_eq!(tick(&solution, AxisName::X, 0).label(), "0");
    assert_eq!(tick(&solution, AxisName::X, 5).label(), "10");
    assert!(tick(&solution, AxisName::X, 0).geometry().is_none());
    assert!(tick(&solution, AxisName::X, 5).geometry().is_none());

    let inner = geometry(tick(&solution, AxisName::X, 1))?;
    assert_px(
        inner.label_anchor().x_px(),
        100.0 + (2.0 - 0.3) / 9.4 * 400.0,
    );
    assert_px(
        inner.segment().start().x_px(),
        100.0 + (2.0 - 0.3) / 9.4 * 400.0,
    );
    Ok(())
}

#[test]
fn formatter_offset_text_is_kept_out_of_the_labels() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(1_000_000.0, 1_000_010.0)?,
        AxisRange::new(0.0, 4.0)?,
        5,
        4,
        TickDirection::Out,
        DPI,
    )?;
    let solution = solve(&request)?;
    let x_axis = solution.x_axis();
    assert_eq!(x_axis.offset().text(), "+1e6");
    assert_eq!(x_axis.offset().value(), 1_000_000.0);
    assert_eq!(x_axis.offset().decimals(), 0);

    let labels: Vec<&str> = x_axis.ticks().iter().map(TickSolution::label).collect();
    assert_eq!(labels, vec!["0", "2", "4", "6", "8", "10"]);
    assert!(!labels.iter().any(|label| label.contains("1000000")));

    let values: Vec<f64> = x_axis.ticks().iter().map(TickSolution::value).collect();
    assert_eq!(
        values,
        vec![
            1_000_000.0,
            1_000_002.0,
            1_000_004.0,
            1_000_006.0,
            1_000_008.0,
            1_000_010.0
        ]
    );
    let anchor = geometry(tick(&solution, AxisName::X, 2))?;
    assert_px(anchor.label_anchor().x_px(), 260.0);
    Ok(())
}

#[test]
fn non_square_canvas_scales_each_axis_independently() -> TestResult {
    let request = AxesRequest::new(
        Canvas::new(1000, 500, DPI)?,
        AxesRect::new(0.0, 0.0, 400.0, 300.0)?,
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        axis_config(5, TickDirection::Out),
        axis_config(4, TickDirection::Out),
    )?;
    let solution = solve(&request)?;
    let x_tick = geometry(tick(&solution, AxisName::X, 1))?;
    let y_tick = geometry(tick(&solution, AxisName::Y, 1))?;
    assert_px(x_tick.label_anchor().x_px(), 80.0);
    assert_px(y_tick.label_anchor().y_px(), 75.0);

    let x_step_px = 400.0 / 10.0;
    let y_step_px = 300.0 / 4.0;
    assert_px(x_tick.label_anchor().x_px(), 2.0 * x_step_px);
    assert_px(y_tick.label_anchor().y_px(), y_step_px);
    assert!(x_step_px < y_step_px);
    Ok(())
}

#[test]
fn dpi_scales_points_exactly_once() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        5,
        4,
        TickDirection::Out,
        144.0,
    )?;
    let solution = solve(&request)?;
    let x_axis = solution.x_axis();
    assert_px(x_axis.tick_style().length_px(), 7.0);
    assert_px(x_axis.tick_style().width_px(), 1.6);
    assert_px(x_axis.tick_style().pad_px(), 7.0);
    assert_px(x_axis.label_style().font_size_px(), 20.0);

    let first = geometry(tick(&solution, AxisName::X, 0))?;
    assert_px(first.segment().end().y_px(), 50.0 - 7.0);
    assert_px(first.label_anchor().y_px(), 50.0 - 14.0);
    Ok(())
}

#[test]
fn dpi_and_font_size_matrix_scales_points_exactly_once() -> TestResult {
    for dpi in [96.0, 100.0, 150.0, 200.0] {
        for size_pt in [8.0, 10.0, 18.0, 24.0] {
            let label = LabelStyle {
                font_size_pt: size_pt,
                ..label_style()
            };
            let request = AxesRequest::new(
                Canvas::new(800, 600, dpi)?,
                AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
                AxisRange::new(0.0, 10.0)?,
                AxisRange::new(0.0, 4.0)?,
                AxisConfig {
                    nbins: 5,
                    tick: tick_style(TickDirection::Out),
                    label,
                },
                axis_config(4, TickDirection::Out),
            )?;
            let solution = solve(&request)?;
            let style = solution.x_axis().label_style();
            let expected = size_pt * dpi / 72.0;
            assert_px(style.font_size_px(), expected);

            let tick_style = solution.x_axis().tick_style();
            assert_px(tick_style.length_px(), 3.5 * dpi / 72.0);
            assert_px(tick_style.width_px(), 0.8 * dpi / 72.0);
            assert_px(tick_style.pad_px(), 3.5 * dpi / 72.0);

            let first = geometry(tick(&solution, AxisName::X, 0))?;
            let outward = 3.5 * dpi / 72.0;
            assert_px(first.segment().end().y_px(), 50.0 - outward);
            assert_px(first.label_anchor().y_px(), 50.0 - 2.0 * outward);
        }
    }
    Ok(())
}

#[test]
fn empty_canvas_is_rejected() {
    assert_eq!(Canvas::new(0, 600, DPI).err(), Some(AxesError::EmptyCanvas));
    assert_eq!(Canvas::new(800, 0, DPI).err(), Some(AxesError::EmptyCanvas));
}

#[test]
fn dpi_must_be_finite_and_positive() {
    assert_eq!(
        Canvas::new(800, 600, 0.0).err(),
        Some(AxesError::InvalidDpi { dpi: 0.0 })
    );
    assert_eq!(
        Canvas::new(800, 600, -1.0).err(),
        Some(AxesError::InvalidDpi { dpi: -1.0 })
    );
    assert!(matches!(
        Canvas::new(800, 600, f64::NAN).err(),
        Some(AxesError::InvalidDpi { dpi }) if dpi.is_nan()
    ));
}

#[test]
fn axes_rect_requires_positive_finite_extent() {
    assert_eq!(
        AxesRect::new(100.0, 50.0, 0.0, 300.0).err(),
        Some(AxesError::InvalidAxesRect)
    );
    assert_eq!(
        AxesRect::new(100.0, 50.0, 400.0, -1.0).err(),
        Some(AxesError::InvalidAxesRect)
    );
    assert_eq!(
        AxesRect::new(f64::INFINITY, 50.0, 400.0, 300.0).err(),
        Some(AxesError::InvalidAxesRect)
    );
}

#[test]
fn axes_rect_must_stay_inside_the_canvas() -> TestResult {
    let rect = AxesRect::new(-10.0, 50.0, 400.0, 300.0)?;
    assert_eq!(
        AxesRequest::new(
            Canvas::new(800, 600, DPI)?,
            rect,
            AxisRange::new(0.0, 10.0)?,
            AxisRange::new(0.0, 4.0)?,
            axis_config(5, TickDirection::Out),
            axis_config(4, TickDirection::Out),
        )
        .err(),
        Some(AxesError::AxesRectOutsideCanvas)
    );

    let request = AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(0.0, 0.0, 800.0, 600.0)?,
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        axis_config(5, TickDirection::Out),
        axis_config(4, TickDirection::Out),
    )?;
    assert_px(request.axes_rect().right_px(), 800.0);
    assert_px(request.axes_rect().top_px(), 600.0);

    let rect = AxesRect::new(500.0, 50.0, 400.0, 300.0)?;
    assert_eq!(
        AxesRequest::new(
            Canvas::new(800, 600, DPI)?,
            rect,
            AxisRange::new(0.0, 10.0)?,
            AxisRange::new(0.0, 4.0)?,
            axis_config(5, TickDirection::Out),
            axis_config(4, TickDirection::Out),
        )
        .err(),
        Some(AxesError::AxesRectOutsideCanvas)
    );
    Ok(())
}

#[test]
fn degenerate_view_span_is_rejected_per_axis() -> TestResult {
    let error = AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        AxisRange::new(5.0, 5.0)?,
        AxisRange::new(0.0, 4.0)?,
        axis_config(5, TickDirection::Out),
        axis_config(4, TickDirection::Out),
    )
    .err();
    assert_eq!(
        error,
        Some(AxesError::DegenerateRange { axis: AxisName::X })
    );

    let error = AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(-2.0, -2.0)?,
        axis_config(5, TickDirection::Out),
        axis_config(4, TickDirection::Out),
    )
    .err();
    assert_eq!(
        error,
        Some(AxesError::DegenerateRange { axis: AxisName::Y })
    );
    Ok(())
}

#[test]
fn style_lengths_must_be_nonnegative_and_finite() -> TestResult {
    let build = |tick: TickStyle| -> Result<Option<AxesError>, AxesError> {
        Ok(AxesRequest::new(
            Canvas::new(800, 600, DPI)?,
            AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
            AxisRange::new(0.0, 10.0)?,
            AxisRange::new(0.0, 4.0)?,
            AxisConfig {
                nbins: 5,
                tick,
                label: label_style(),
            },
            axis_config(4, TickDirection::Out),
        )
        .err())
    };

    let mut style = tick_style(TickDirection::Out);
    style.length_pt = -1.0;
    assert_eq!(
        build(style)?,
        Some(AxesError::InvalidStyleParameter {
            name: "tick_length"
        })
    );

    let mut style = tick_style(TickDirection::Out);
    style.width_pt = f64::NAN;
    assert_eq!(
        build(style)?,
        Some(AxesError::InvalidStyleParameter { name: "tick_width" })
    );

    let mut style = tick_style(TickDirection::Out);
    style.pad_pt = f64::INFINITY;
    assert_eq!(
        build(style)?,
        Some(AxesError::InvalidStyleParameter { name: "tick_pad" })
    );
    Ok(())
}

#[test]
fn label_font_size_must_be_positive() -> TestResult {
    let build = |font_size_pt: f64| -> Result<Option<AxesError>, AxesError> {
        Ok(AxesRequest::new(
            Canvas::new(800, 600, DPI)?,
            AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
            AxisRange::new(0.0, 10.0)?,
            AxisRange::new(0.0, 4.0)?,
            AxisConfig {
                nbins: 5,
                tick: tick_style(TickDirection::Out),
                label: LabelStyle {
                    font_size_pt,
                    unicode_minus: true,
                    offset_mode: OffsetMode::Auto,
                    scientific: true,
                    power_limits: (-5, 6),
                    offset_threshold: 4,
                },
            },
            axis_config(4, TickDirection::Out),
        )
        .err())
    };
    assert_eq!(
        build(0.0)?,
        Some(AxesError::InvalidStyleParameter {
            name: "label_fontsize"
        })
    );
    Ok(())
}

#[test]
fn nbins_must_stay_within_the_shared_limit() -> TestResult {
    let request = AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        axis_config(0, TickDirection::Out),
        axis_config(4, TickDirection::Out),
    )
    .err();
    assert_eq!(
        request,
        Some(AxesError::Axis(AxisError::InvalidParameter {
            name: "nbins"
        }))
    );

    let request = AxesRequest::new(
        Canvas::new(800, 600, DPI)?,
        AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        axis_config(MAX_TICKS + 1, TickDirection::Out),
        axis_config(4, TickDirection::Out),
    )
    .err();
    assert_eq!(
        request,
        Some(AxesError::Axis(AxisError::InvalidParameter {
            name: "nbins"
        }))
    );
    Ok(())
}

#[test]
fn non_default_power_limits_force_scientific_notation() -> TestResult {
    let default_solution = solve(&request_with_label(label_style())?)?;
    assert_eq!(default_solution.x_axis().offset().text(), "");
    let default_labels: Vec<&str> = default_solution
        .x_axis()
        .ticks()
        .iter()
        .map(TickSolution::label)
        .collect();
    assert_eq!(
        default_labels,
        vec!["1000", "1001", "1002", "1003", "1004", "1005"]
    );

    let label = LabelStyle {
        power_limits: (0, 3),
        ..label_style()
    };
    let solution = solve(&request_with_label(label)?)?;
    let x_axis = solution.x_axis();
    assert_eq!(x_axis.offset().text(), "1e3");
    assert_eq!(x_axis.offset().order_of_magnitude(), 3);
    assert_eq!(x_axis.offset().value(), 0.0);
    let labels: Vec<&str> = x_axis.ticks().iter().map(TickSolution::label).collect();
    assert_eq!(
        labels,
        vec!["1.000", "1.001", "1.002", "1.003", "1.004", "1.005"]
    );
    assert_eq!(x_axis.offset().decimals(), 3);
    Ok(())
}

#[test]
fn non_default_offset_threshold_forces_the_additive_offset() -> TestResult {
    let default_solution = solve(&request_with_label(label_style())?)?;
    assert_eq!(default_solution.x_axis().offset().text(), "");

    let label = LabelStyle {
        offset_threshold: 2,
        ..label_style()
    };
    let solution = solve(&request_with_label(label)?)?;
    let x_axis = solution.x_axis();
    assert_eq!(x_axis.offset().text(), "+1e3");
    assert_eq!(x_axis.offset().value(), 1_000.0);
    assert_eq!(x_axis.offset().order_of_magnitude(), 0);
    assert_eq!(x_axis.offset().decimals(), 0);
    let labels: Vec<&str> = x_axis.ticks().iter().map(TickSolution::label).collect();
    assert_eq!(labels, vec!["0", "1", "2", "3", "4", "5"]);
    Ok(())
}

#[test]
fn zero_tick_length_keeps_the_pad_for_every_direction() -> TestResult {
    for direction in [TickDirection::Out, TickDirection::In, TickDirection::InOut] {
        let request = AxesRequest::new(
            Canvas::new(800, 600, DPI)?,
            AxesRect::new(100.0, 50.0, 400.0, 300.0)?,
            AxisRange::new(0.0, 10.0)?,
            AxisRange::new(0.0, 4.0)?,
            AxisConfig {
                nbins: 5,
                tick: TickStyle {
                    length_pt: 0.0,
                    width_pt: 0.8,
                    pad_pt: 3.5,
                    direction,
                },
                label: label_style(),
            },
            axis_config(4, direction),
        )?;
        let solution = solve(&request)?;
        let first = geometry(tick(&solution, AxisName::X, 0))?;
        assert_eq!(first.segment().length_px(), 0.0);
        assert_px(first.label_anchor().y_px(), 50.0 - TICK_PX);
        assert_px(solution.x_axis().tick_style().length_px(), 0.0);
    }
    Ok(())
}

#[test]
fn dpi_72_keeps_point_sizes_one_to_one() -> TestResult {
    let request = request_with_limits(
        AxisRange::new(0.0, 10.0)?,
        AxisRange::new(0.0, 4.0)?,
        5,
        4,
        TickDirection::In,
        72.0,
    )?;
    let solution = solve(&request)?;
    let x_axis = solution.x_axis();
    assert_px(x_axis.tick_style().length_px(), 3.5);
    assert_px(x_axis.tick_style().width_px(), 0.8);
    assert_px(x_axis.tick_style().pad_px(), 3.5);
    assert_px(x_axis.label_style().font_size_px(), 10.0);
    let first = geometry(tick(&solution, AxisName::X, 0))?;
    assert_px(first.segment().end().y_px(), 50.0 + 3.5);
    assert_px(first.label_anchor().y_px(), 50.0 - 3.5);
    Ok(())
}

#[test]
fn formatter_parameters_must_fit_the_shared_formatter() -> TestResult {
    let out_of_range = LabelStyle {
        power_limits: (0, 400),
        ..label_style()
    };
    assert_eq!(
        request_with_label(out_of_range).err(),
        Some(AxesError::InvalidFormatterParameter {
            name: "power_limits"
        })
    );

    let below_range = LabelStyle {
        power_limits: (-400, 6),
        ..label_style()
    };
    assert_eq!(
        request_with_label(below_range).err(),
        Some(AxesError::InvalidFormatterParameter {
            name: "power_limits"
        })
    );

    let inverted = LabelStyle {
        power_limits: (3, 0),
        ..label_style()
    };
    assert_eq!(
        request_with_label(inverted).err(),
        Some(AxesError::InvalidFormatterParameter {
            name: "power_limits"
        })
    );

    let forced = LabelStyle {
        power_limits: (3, 3),
        ..label_style()
    };
    let solution = solve(&request_with_label(forced)?)?;
    assert_eq!(solution.x_axis().offset().text(), "1e3");

    let too_large = LabelStyle {
        offset_threshold: 310,
        ..label_style()
    };
    assert_eq!(
        request_with_label(too_large).err(),
        Some(AxesError::InvalidFormatterParameter {
            name: "offset_threshold"
        })
    );

    let boundary = LabelStyle {
        offset_threshold: 309,
        ..label_style()
    };
    assert!(request_with_label(boundary).is_ok());
    Ok(())
}
