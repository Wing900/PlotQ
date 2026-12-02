use super::aspect::{Adjustable, AspectRequest, AxesBox, solve_aspect};
use super::range::{
    DataBounds, RangeRequest,
    limits::{RangeLocator, autoscale_with_locator},
};
use super::scale::Scale;
use super::subplot::{GridRequest, solve_grid};
use super::{AutoLocator, AxisRange, MaxNLocator, Prune};

type LocatorCase = (bool, bool, bool, bool, [f64; 2], [f64; 2], &'static [f64]);
type RangeCase = (Option<f64>, &'static [f64], f64, &'static [f64], [f64; 2]);
type AspectCase = (
    bool,
    Option<f64>,
    Option<f64>,
    [f64; 2],
    f64,
    [f64; 4],
    [[f64; 2]; 2],
);
type GridCase = (
    &'static [f64],
    &'static [f64],
    f64,
    &'static [[f64; 2]],
    &'static [[f64; 2]],
);
include!("layout_reference.rs");

fn range(pair: [f64; 2]) -> AxisRange {
    AxisRange::new(pair[0], pair[1]).unwrap()
}
fn close(index: usize, actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 2e-13 * expected.abs().max(1.0),
        "case {index}: {actual} != {expected}"
    );
}

#[test]
fn locator_view_limits_reference() {
    for (index, &(auto, rounding, integer, symmetric, endpoints, expected, expected_ticks)) in
        LOCATORS.iter().enumerate()
    {
        let (actual, ticks) = if auto {
            let locator = AutoLocator::new();
            (
                locator.view_limits(range(endpoints), rounding).unwrap(),
                locator
                    .tick_values_with_rounding(range(endpoints), rounding)
                    .unwrap(),
            )
        } else {
            let mut locator = MaxNLocator::new(5).unwrap();
            locator.set_integer(integer);
            locator.set_symmetric(symmetric);
            locator.set_prune(Prune::Both);
            (
                locator.view_limits(range(endpoints), rounding).unwrap(),
                locator
                    .tick_values_with_rounding(range(endpoints), rounding)
                    .unwrap(),
            )
        };
        close(index, actual.min(), expected[0]);
        close(index, actual.max(), expected[1]);
        assert_eq!(ticks.len(), expected_ticks.len(), "case {index}");
        for (a, b) in ticks.iter().zip(expected_ticks) {
            close(index, *a, *b);
        }
    }
}

#[test]
fn rounded_autoscale_reference() {
    let linear = MaxNLocator::new(5).unwrap();
    for (index, &(base, data, margin, sticky, expected)) in RANGES.iter().enumerate() {
        let scale = base
            .map(|b| Scale::log(b).unwrap())
            .unwrap_or(Scale::Linear);
        let locator = if base.is_some() {
            RangeLocator::Log
        } else {
            RangeLocator::MaxN(&linear)
        };
        let request = RangeRequest {
            current: range([0.0, 1.0]),
            autoscale: true,
            explicit_view: false,
            scale,
            margin,
            sticky,
        };
        let solution = autoscale_with_locator(
            DataBounds::from_values(data.iter().copied()),
            request,
            locator,
            false,
            true,
        )
        .unwrap();
        close(index, solution.view.min(), expected[0]);
        close(index, solution.view.max(), expected[1]);
    }
}

fn aspect_request() -> AspectRequest {
    AspectRequest {
        position: AxesBox {
            left: 0.1,
            bottom: 0.2,
            width: 0.7,
            height: 0.6,
        },
        figure_aspect: 0.5,
        data_aspect: Some(1.0),
        box_aspect: None,
        anchor: [0.5, 0.5],
        adjustable: Adjustable::DataLimits,
        view: [range([6.0, 0.0]), range([-1.0, 3.0])],
        data: [Some(range([0.5, 5.0])), Some(range([-0.5, 2.0]))],
        shared: [false, false],
        twinned: false,
        autoscale: [false, false],
    }
}

#[test]
fn aspect_reference() {
    for (index, &(adjust_box, data_aspect, box_aspect, anchor, figure_aspect, expected, view)) in
        ASPECTS.iter().enumerate()
    {
        let input = AspectRequest {
            adjustable: if adjust_box {
                Adjustable::Box
            } else {
                Adjustable::DataLimits
            },
            data_aspect,
            box_aspect,
            anchor,
            figure_aspect,
            ..aspect_request()
        };
        let result = solve_aspect(input).unwrap();
        for (a, b) in [
            result.position.left,
            result.position.bottom,
            result.position.width,
            result.position.height,
        ]
        .into_iter()
        .zip(expected)
        {
            close(index, a, b);
        }
        for (a, b) in result.view.into_iter().zip(view) {
            close(index, a.min(), b[0]);
            close(index, a.max(), b[1]);
        }
    }
}

#[test]
fn aspect_shared_and_twinned_constraints() {
    let mut input = aspect_request();
    input.shared = [true, true];
    assert!(solve_aspect(input).is_err());
    input.shared = [true, false];
    assert_eq!(solve_aspect(input).unwrap().view[0], input.view[0]);
    input.shared = [false, true];
    assert_eq!(solve_aspect(input).unwrap().view[1], input.view[1]);
    input.adjustable = Adjustable::Box;
    input.twinned = true;
    assert!(solve_aspect(input).is_err());
}

#[test]
fn grid_reference_and_nested_spans() {
    for (index, &(rows, columns, spacing, expected_rows, expected_columns)) in
        GRIDS.iter().enumerate()
    {
        let grid = solve_grid(GridRequest {
            bounds: AxesBox {
                left: 0.1,
                bottom: 0.2,
                width: 0.8,
                height: 0.6,
            },
            row_ratios: rows,
            column_ratios: columns,
            wspace: spacing,
            hspace: spacing,
        })
        .unwrap();
        for (a, b) in grid
            .rows()
            .iter()
            .zip(expected_rows)
            .chain(grid.columns().iter().zip(expected_columns))
        {
            close(index, a[0], b[0]);
            close(index, a[1], b[1]);
        }
        let whole = grid.span(0..rows.len(), 0..columns.len()).unwrap();
        close(index, whole.width, 0.8);
        close(index, whole.height, 0.6);
        assert!(grid.span(0..rows.len() + 1, 0..1).is_err());
        let child = solve_grid(GridRequest {
            bounds: whole,
            row_ratios: &[1.0],
            column_ratios: &[1.0],
            wspace: 0.2,
            hspace: 0.2,
        })
        .unwrap();
        assert_eq!(child.span(0..1, 0..1).unwrap(), whole);
    }
}
