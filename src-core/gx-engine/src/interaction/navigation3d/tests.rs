use super::*;
use crate::{model::figure::ViewId, solve::scale::Scale};

struct OrbitCase {
    style: u8,
    angles: [f64; 3],
    previous: [f64; 2],
    current: [f64; 2],
    pseudo: [f64; 2],
    size: f64,
    border: f64,
    control: bool,
    expected: [f64; 3],
    changed: bool,
    ambiguous: bool,
}
struct PanCase {
    logarithmic: bool,
    constraint: u8,
    limits: [[f64; 2]; 3],
    delta: [f64; 2],
    basis: [[f64; 3]; 3],
    aspect: [f64; 3],
    distance: f64,
    expected: [[f64; 2]; 3],
}
struct ZoomCase {
    logarithmic: bool,
    limits: [[f64; 2]; 3],
    basis: [[f64; 3]; 3],
    factors: [f64; 3],
    equal_axes: [bool; 3],
    expected: [[f64; 2]; 3],
}
#[derive(Debug)]
enum SharedEvent {
    Notify(usize, usize, [[[f64; 2]; 3]; 3]),
    DrawIdle(usize),
}
include!("reference_cases.rs");

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 2e-12 + 2e-12 * expected.abs(),
        "{actual:?} != {expected:?}"
    );
}
fn ranges(actual: [[f64; 2]; 3], expected: [[f64; 2]; 3]) {
    for (a, b) in actual
        .into_iter()
        .flatten()
        .zip(expected.into_iter().flatten())
    {
        close(a, b);
    }
}
fn scales(log: bool) -> [Scale; 3] {
    if log {
        [
            Scale::log(10.0).unwrap(),
            Scale::Linear,
            Scale::log(2.0).unwrap(),
        ]
    } else {
        [Scale::Linear; 3]
    }
}
fn style(index: u8) -> RotationStyle {
    match index {
        0 => RotationStyle::Azel,
        1 => RotationStyle::Trackball,
        2 => RotationStyle::Sphere,
        _ => RotationStyle::Arcball,
    }
}

#[test]
fn all_rotation_styles_match_fixed_official_callbacks() {
    assert_eq!(ORBITS.len(), 192);
    for (index, case) in ORBITS.iter().enumerate() {
        let result = orbit(OrbitRequest {
            angles: case.angles,
            previous: case.previous,
            current: case.current,
            pseudo_size: case.pseudo,
            policy: RotationPolicy {
                style: style(case.style),
                size: case.size,
                border: case.border,
                snap_degrees: 5.0,
            },
            control: case.control,
        })
        .unwrap();
        assert_eq!(result.is_some(), case.changed, "case {index}");
        if let Some(result) = result {
            assert_eq!(result.ambiguous, case.ambiguous, "case {index}");
            for (actual, expected) in result.angles.into_iter().zip(case.expected) {
                close(actual, expected);
            }
        }
    }
    assert_eq!(RotationPolicy::default().style, RotationStyle::Arcball);
}

#[test]
fn pan_and_anisotropic_zoom_match_fixed_official_setters() {
    assert_eq!(PANS.len(), 18);
    assert_eq!(ZOOMS.len(), 24);
    for case in PANS {
        let result = pan(PanRequest {
            limits: case.limits,
            scales: scales(case.logarithmic),
            basis: case.basis,
            box_aspect: case.aspect,
            distance: case.distance,
            delta: case.delta,
            constraint: match case.constraint {
                1 => AxisConstraint::X,
                2 => AxisConstraint::Y,
                _ => AxisConstraint::Both,
            },
        })
        .unwrap();
        ranges(result, case.expected);
    }
    for case in ZOOMS {
        ranges(
            zoom_in_view_basis(
                case.limits,
                scales(case.logarithmic),
                case.basis,
                case.factors,
                case.equal_axes,
            )
            .unwrap(),
            case.expected,
        );
    }
}

#[test]
fn shared_callbacks_observe_official_intermediate_states_and_order() {
    let ids = [
        ViewId {
            owner: 7,
            slot: 0,
            generation: 1,
        },
        ViewId {
            owner: 7,
            slot: 1,
            generation: 1,
        },
        ViewId {
            owner: 9,
            slot: 0,
            generation: 1,
        },
    ];
    let groups: [Vec<ViewId>; 3] =
        SHARED_GROUPS.map(|group| group.iter().map(|&index| ids[index]).collect());
    let actions = shared_range_actions(
        ids[0],
        SHARED_AFTER[0],
        groups.each_ref().map(Vec::as_slice),
        None,
    )
    .unwrap();
    let mut current = SHARED_BEFORE;
    let mut event = 0;
    for action in actions {
        match action {
            RangeAction::Set {
                view,
                axis,
                limits,
                autoscale,
            } => {
                assert_eq!(autoscale, None);
                current[ids.iter().position(|id| *id == view).unwrap()][axis] = limits;
            }
            RangeAction::Notify { view, axis } => {
                let SharedEvent::Notify(expected_view, expected_axis, expected) =
                    SHARED_EVENTS[event]
                else {
                    panic!("wrong callback kind")
                };
                assert_eq!(view, ids[expected_view]);
                assert_eq!(axis, expected_axis);
                for (actual, expected) in current.into_iter().zip(expected) {
                    ranges(actual, expected);
                }
                event += 1;
            }
            RangeAction::DrawIdle { view } => {
                let SharedEvent::DrawIdle(expected_view) = SHARED_EVENTS[event] else {
                    panic!("wrong callback kind")
                };
                assert_eq!(view, ids[expected_view]);
                event += 1;
            }
        }
    }
    assert_eq!(event, SHARED_EVENTS.len());
    for (actual, expected) in current.into_iter().zip(SHARED_AFTER) {
        ranges(actual, expected);
    }
}

fn context() -> NavigationContext<'static> {
    NavigationContext {
        view: ViewId {
            owner: 7,
            slot: 2,
            generation: 1,
        },
        target_generation: 1,
        has_matrix: true,
        toolbar_active: false,
        angles: [30.0, -60.0, 0.0],
        limits: [[-1.0, 1.0]; 3],
        scales: [Scale::Linear; 3],
        basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        box_aspect: [1.0; 3],
        distance: 7.5,
        pseudo_size: ORBITS[0].pseudo,
        rotation: RotationPolicy::default(),
        buttons: MouseBindings::default(),
    }
}
fn motion(sequence: u64, view: Option<ViewId>, position: Option<[f64; 2]>) -> GestureEvent {
    GestureEvent::Motion {
        sequence,
        in_axes: view,
        position,
        pan_position: position,
        control: false,
    }
}

#[test]
fn ordered_gestures_preserve_early_returns_capture_and_distance_semantics() {
    let c = context();
    let mut state = GestureState::default();
    assert!(
        !state
            .handle(motion(1, Some(c.view), Some([0.0; 2])), &c)
            .unwrap()
            .draw_idle
    );
    state
        .handle(
            GestureEvent::Press {
                sequence: 2,
                in_axes: Some(c.view),
                position: [0.0; 2],
                button: 1,
            },
            &c,
        )
        .unwrap();
    assert!(
        !state
            .handle(motion(3, Some(c.view), Some([0.0; 2])), &c)
            .unwrap()
            .draw_idle
    );
    assert!(
        !state
            .handle(motion(4, None, Some([0.05; 2])), &c)
            .unwrap()
            .draw_idle
    );
    assert_eq!(state.previous(), Some([0.0; 2]));
    assert!(
        !state
            .handle(motion(5, Some(c.view), None), &c)
            .unwrap()
            .draw_idle
    );
    let moved = state
        .handle(motion(6, Some(c.view), Some([0.01, 0.02])), &c)
        .unwrap();
    let Some(NavigationProposal::Orbit {
        angles,
        source_distance,
        ambiguous,
    }) = moved.proposal
    else {
        panic!("missing orbit proposal")
    };
    assert!(moved.draw_idle);
    assert_eq!(source_distance, 10.0);
    assert!(!ambiguous);
    for (actual, expected) in angles.into_iter().zip(ORBITS[144].expected) {
        close(actual, expected);
    }
    let previous = state.previous();
    assert_eq!(
        state
            .handle(motion(6, Some(c.view), Some([0.1, 0.2])), &c)
            .unwrap_err(),
        NavigationError::EventOrder
    );
    assert_eq!(state.previous(), previous);
    state
        .handle(GestureEvent::Release { sequence: 7 }, &c)
        .unwrap();
    assert_eq!(state.button(), None);
    assert!(
        !state
            .handle(motion(8, Some(c.view), Some([0.1, 0.2])), &c)
            .unwrap()
            .draw_idle
    );
}

#[test]
fn pan_uses_integer_pixel_projection_while_next_pointer_uses_full_event_precision() {
    let c = context();
    let mut state = GestureState::default();
    state
        .handle(
            GestureEvent::Press {
                sequence: 1,
                in_axes: Some(c.view),
                position: [0.0; 2],
                button: 2,
            },
            &c,
        )
        .unwrap();
    let outcome = state
        .handle(
            GestureEvent::Motion {
                sequence: 2,
                in_axes: Some(c.view),
                position: Some([0.01, 0.02]),
                pan_position: Some([0.009, 0.018]),
                control: false,
            },
            &c,
        )
        .unwrap();
    let Some(NavigationProposal::Limits(actual)) = outcome.proposal else {
        panic!("missing pan")
    };
    ranges(actual, [[-1.135, 0.865], [-1.27, 0.73], [-1.0, 1.0]]);
    assert_eq!(state.previous(), Some([0.01, 0.02]));
    let before = state.previous();
    assert!(
        state
            .handle(motion(3, Some(c.view), Some([f64::NAN, 0.0])), &c)
            .is_err()
    );
    assert_eq!(state.previous(), before);
}

#[test]
fn zoom_zero_motion_still_proposes_setters_and_release_is_not_coalesced() {
    let c = context();
    let mut state = GestureState::default();
    state
        .handle(
            GestureEvent::Press {
                sequence: 1,
                in_axes: Some(c.view),
                position: [0.0; 2],
                button: 3,
            },
            &c,
        )
        .unwrap();
    let outcome = state
        .handle(motion(2, Some(c.view), Some([0.0; 2])), &c)
        .unwrap();
    assert!(outcome.draw_idle);
    assert!(
        matches!(outcome.proposal,Some(NavigationProposal::Limits(limits)) if limits==c.limits)
    );
    state
        .handle(GestureEvent::Release { sequence: 3 }, &c)
        .unwrap();
    assert!(
        state
            .handle(motion(4, Some(c.view), Some([0.1; 2])), &c)
            .unwrap()
            .proposal
            .is_none()
    );
    assert_eq!(wheel_zoom(c.limits, c.scales, f64::NAN).unwrap(), None);
    assert_eq!(
        wheel_zoom(c.limits, c.scales, 40.0).unwrap(),
        wheel_zoom(c.limits, c.scales, 20.0).unwrap()
    );
}

#[test]
fn resize_or_generation_change_cancels_capture() {
    let mut c = context();
    let mut state = GestureState::default();
    state
        .handle(
            GestureEvent::Press {
                sequence: 1,
                in_axes: Some(c.view),
                position: [0.0; 2],
                button: 1,
            },
            &c,
        )
        .unwrap();
    c.target_generation = 2;
    assert!(
        state
            .handle(motion(2, Some(c.view), Some([0.1; 2])), &c)
            .unwrap()
            .cancelled
    );
    assert_eq!(state.button(), None);
    state
        .handle(
            GestureEvent::Press {
                sequence: 3,
                in_axes: Some(c.view),
                position: [0.0; 2],
                button: 1,
            },
            &c,
        )
        .unwrap();
    c.view.generation += 1;
    assert!(
        state
            .handle(motion(4, Some(c.view), Some([0.1; 2])), &c)
            .unwrap()
            .cancelled
    );
}

#[test]
fn new_press_after_resize_reacquires_in_the_same_event() {
    let mut c = context();
    let mut state = GestureState::default();
    state
        .handle(
            GestureEvent::Press {
                sequence: 1,
                in_axes: Some(c.view),
                position: [0.0; 2],
                button: 1,
            },
            &c,
        )
        .unwrap();
    c.target_generation = 2;
    let result = state
        .handle(
            GestureEvent::Press {
                sequence: 2,
                in_axes: Some(c.view),
                position: [0.1; 2],
                button: 2,
            },
            &c,
        )
        .unwrap();
    assert!(result.cancelled);
    assert_eq!(state.button(), Some(2));
    assert_eq!(state.previous(), Some([0.1; 2]));
}

#[test]
fn shared_view_orbit_does_not_reset_sibling_distance() {
    let ids = [
        ViewId {
            owner: 7,
            slot: 0,
            generation: 1,
        },
        ViewId {
            owner: 7,
            slot: 1,
            generation: 1,
        },
        ViewId {
            owner: 9,
            slot: 0,
            generation: 1,
        },
    ];
    let actions = shared_camera_actions(ids[0], SHARED_VIEW_ANGLES[0], 2, &ids[..2]).unwrap();
    let mut angles = SHARED_VIEW_BEFORE;
    let mut distances = [7.5, 12.0, 6.0];
    for action in actions {
        match action {
            CameraAction::ResetSourceDistance { view, distance } => {
                distances[ids.iter().position(|id| *id == view).unwrap()] = distance
            }
            CameraAction::SetAngles {
                view,
                angles: new,
                vertical_axis,
            } => {
                assert_eq!(vertical_axis, 2);
                angles[ids.iter().position(|id| *id == view).unwrap()] = new;
            }
        }
    }
    assert_eq!(distances, SHARED_VIEW_DISTANCES);
    for (actual, expected) in angles
        .into_iter()
        .flatten()
        .zip(SHARED_VIEW_ANGLES.into_iter().flatten())
    {
        close(actual, expected);
    }
}
