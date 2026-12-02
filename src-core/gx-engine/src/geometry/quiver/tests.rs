use super::*;

struct Case {
    units: Units,
    scale_units: Option<Units>,
    pivot: Pivot,
    mode: usize,
    scale: Option<f64>,
    width: Option<f64>,
    shape: [f64; 5],
    dpi: f64,
    limits: [[f64; 2]; 2],
    display: [[f64; 2]; 2],
    logarithmic: bool,
    log_clip: bool,
    data_max: f64,
    offsets: [Point2; 3],
    u: [f64; 3],
    v: [f64; 3],
    umask: [bool; 3],
    vmask: [bool; 3],
    cmask: [bool; 3],
    expected: [[Point2; 8]; 3],
    visible: [bool; 3],
    resolved: [f64; 3],
}
include!("reference_cases.rs");

const XY: [Point2; 3] = [[0.2, 0.3], [1.0, 2.0], [3.0, 4.0]];
const COLORS: [f64; 3] = [0.1, 0.5, 0.9];
const DEGREES: [f64; 3] = [90.0, f64::NAN, -30.0];

fn pair(values: [f64; 2]) -> AxisRange {
    AxisRange::new(values[0], values[1]).unwrap()
}
fn request(case: &Case) -> QuiverRequest<'_> {
    let [headwidth, headlength, headaxislength, minshaft, minlength] = case.shape;
    QuiverRequest {
        xy: &XY,
        offsets: &case.offsets,
        u: Component {
            values: &case.u,
            mask: Some(&case.umask),
        },
        v: Component {
            values: &case.v,
            mask: Some(&case.vmask),
        },
        color: Some(Component {
            values: &COLORS,
            mask: Some(&case.cmask),
        }),
        angles: match case.mode {
            0 => Angles::Uv,
            1 => Angles::Xy,
            _ => Angles::Degrees(Component {
                values: &DEGREES,
                mask: None,
            }),
        },
        style: QuiverStyle {
            scale: case.scale,
            width: case.width,
            units: case.units,
            scale_units: case.scale_units,
            pivot: case.pivot,
            headwidth,
            headlength,
            headaxislength,
            minshaft,
            minlength,
        },
        view: QuiverView {
            data_transform: DataTransform {
                scales: [
                    if case.logarithmic {
                        Scale::log(10.0).unwrap()
                    } else {
                        Scale::Linear
                    },
                    Scale::Linear,
                ],
                limits: case.limits.map(pair),
                display: case.display.map(pair),
                log_clip: [case.log_clip, true],
            },
            offset_transform: [17.0, 0.0, 0.0, 23.0, 50.0, 40.0],
            axes_size: case.display.map(|p| p[1] - p[0]),
            view_span: case.limits.map(|p| p[1] - p[0]),
            data_extent_max: case.data_max,
            dpi: case.dpi,
        },
    }
}

fn close(index: usize, actual: f64, expected: f64) {
    if expected.is_nan() {
        assert!(actual.is_nan(), "case {index}: expected NaN");
        return;
    }
    if expected.is_infinite() {
        assert_eq!(actual, expected, "case {index}");
        return;
    }
    assert!(
        (actual - expected).abs() <= 3e-12 * expected.abs().max(1e-3),
        "case {index}: {actual} != {expected}"
    );
}

#[test]
fn matplotlib_quiver_reference() {
    for (index, case) in CASES.iter().enumerate() {
        let result = solve_quiver(request(case)).unwrap();
        for (a, b) in [result.scale, result.width, result.pixels_per_unit]
            .into_iter()
            .zip(case.resolved)
        {
            close(index, a, b);
        }
        assert_eq!(result.arrows.len(), 3);
        for (slot, arrow) in result.arrows.iter().enumerate() {
            assert_eq!(
                arrow.visible, case.visible[slot],
                "case {index}, slot {slot}"
            );
            if arrow.visible {
                for (actual, expected) in arrow
                    .vertices
                    .iter()
                    .flatten()
                    .zip(case.expected[slot].iter().flatten())
                {
                    close(index, *actual, *expected);
                }
            }
        }
    }
}

#[test]
fn dot_commands_close_once_and_masked_slots_emit_nothing() {
    let mut input = request(&CASES[1]);
    input.style.scale = Some(1.0);
    input.style.width = Some(0.06);
    input.u = Component {
        values: &[0.0],
        mask: None,
    };
    input.v = Component {
        values: &[0.0],
        mask: None,
    };
    input.color = None;
    input.angles = Angles::Uv;
    let result = solve_quiver(input).unwrap();
    assert!(result.arrows.iter().all(|a| a.dot && a.visible));
    let mut commands = Vec::new();
    result.append_path(0, &mut commands).unwrap();
    assert_eq!(commands.len(), 7);
    assert!(matches!(commands[0], PathCommand::MoveTo(_)));
    assert!(matches!(commands[6], PathCommand::ClosePath));
    input.u.mask = Some(&[true]);
    let hidden = solve_quiver(input).unwrap();
    hidden.append_path(0, &mut commands).unwrap();
    assert_eq!(commands.len(), 7);
    assert!(hidden.append_path(3, &mut commands).is_err());
}

#[test]
fn automatic_values_remain_explicit_across_view_and_data_updates() {
    let mut input = request(&CASES[1]);
    input.style.scale = None;
    input.style.width = None;
    let first = solve_quiver(input).unwrap();
    input.style.scale = Some(first.scale);
    input.style.width = Some(first.width);
    input.view.axes_size[0] *= 2.0;
    input.view.dpi *= 2.0;
    input.u = Component {
        values: &[5.0],
        mask: None,
    };
    let update = solve_quiver(input).unwrap();
    assert_eq!(update.scale, first.scale);
    assert_eq!(update.width, first.width);
    assert_ne!(update.arrows[0].vertices, first.arrows[0].vertices);
}

#[test]
fn invalid_lengths_and_nonfinite_data_are_handled_at_boundary() {
    let mut input = request(&CASES[1]);
    input.u.values = &[1.0, 2.0];
    assert!(solve_quiver(input).is_err());
    input.u = Component {
        values: &[f64::NAN],
        mask: None,
    };
    let result = solve_quiver(input).unwrap();
    assert!(result.arrows.iter().all(|a| !a.visible));
    input.xy = &[];
    input.offsets = &[];
    input.u.values = &[];
    input.v.values = &[];
    input.u.mask = None;
    input.v.mask = None;
    input.color = None;
    let empty = solve_quiver(input).unwrap();
    assert!(empty.arrows.is_empty());
}

#[test]
fn masked_degrees_are_zero_and_zero_scale_masks_invalid_geometry() {
    let mut input = request(&CASES[1]);
    input.style.scale_units = None;
    input.style.scale = Some(1.0);
    input.style.width = Some(0.02);
    input.color = None;
    input.u = Component {
        values: &[1.0],
        mask: None,
    };
    input.v = Component {
        values: &[0.0],
        mask: None,
    };
    input.angles = Angles::Degrees(Component {
        values: &[90.0],
        mask: Some(&[true]),
    });
    let masked = solve_quiver(input).unwrap();
    input.angles = Angles::Degrees(Component {
        values: &[0.0],
        mask: None,
    });
    assert_eq!(masked.arrows, solve_quiver(input).unwrap().arrows);
    input.style.scale = Some(0.0);
    input.u.values = &[0.0];
    assert!(
        solve_quiver(input)
            .unwrap()
            .arrows
            .iter()
            .all(|a| !a.visible)
    );
    input.u.values = &[1.0];
    // Infinite length is clipped to the official 2^16 width-unit limit.
    let clipped = solve_quiver(input).unwrap();
    assert!(clipped.arrows.iter().all(|a| a.visible));
}
