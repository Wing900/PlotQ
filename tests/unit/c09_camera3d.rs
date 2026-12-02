//! Numeric contract against the pinned mplot3d oracle.

use matplotlib_gx_core::solve::camera3d::{
    Camera3dRequest, Projection3d, divide_clip, solve_camera3d,
};

struct Case {
    name: &'static str,
    request: Camera3dRequest,
    points: [[f64; 3]; 3],
    matrix: [[f64; 4]; 4],
    clip: [[f64; 4]; 3],
}

include!("../fixtures/c09-camera3d/oracle.rs");

fn close<const N: usize>(actual: [f64; N], expected: [f64; N], name: &str) {
    for (a, e) in actual.into_iter().zip(expected) {
        assert!(
            (a - e).abs() <= 2e-12 * e.abs().max(1.0),
            "{name}: {a} != {e}"
        );
    }
}

#[test]
fn matches_matplotlib_matrix_and_homogeneous_anchors() {
    for case in CASES {
        let camera = solve_camera3d(case.request).unwrap();
        for (actual, expected) in camera.data_to_clip_matrix().into_iter().zip(case.matrix) {
            close(actual, expected, case.name);
        }
        for (point, expected) in case.points.into_iter().zip(case.clip) {
            close(
                camera.project_homogeneous(point).unwrap(),
                expected,
                case.name,
            );
        }
    }
}

#[test]
fn preserves_signed_limits_and_projection_w() {
    assert!(solve_camera3d(CASES[2].request).unwrap().world_matrix()[0][0] < 0.0);
    for (case, w) in [(&CASES[0], 20.0), (&CASES[1], 10.0), (&CASES[4], 20.0)] {
        close(
            [solve_camera3d(case.request)
                .unwrap()
                .project_homogeneous(case.points[0])
                .unwrap()[3]],
            [w],
            case.name,
        );
    }
}

#[test]
fn projected_bounds_preserve_depth_and_map_xy() {
    let bounds = [[-0.25, 0.5], [-0.3, 0.2]];
    for case in CASES {
        let camera = solve_camera3d(case.request).unwrap();
        let mapped = camera.with_projected_bounds(bounds).unwrap();
        for point in case.points {
            let original = camera.project_homogeneous(point).unwrap();
            let actual = mapped.project_homogeneous(point).unwrap();
            close(
                [actual[2], actual[3]],
                [original[2], original[3]],
                case.name,
            );
            for axis in 0..2 {
                let [lo, hi] = bounds[axis];
                let expected =
                    0.25 * (original[axis] - lo * original[3]) / (hi - lo) - 0.125 * original[3];
                close([actual[axis]], [expected], case.name);
            }
        }
    }
    for bounds in [
        [[0., 0.], [-1., 1.]],
        [[1., -1.], [-1., 1.]],
        [[f64::NAN, 1.], [-1., 1.]],
    ] {
        assert!(
            solve_camera3d(CASES[0].request)
                .unwrap()
                .with_projected_bounds(bounds)
                .is_err()
        );
    }
}

#[test]
fn rejects_invalid_camera() {
    let request = CASES[1].request;
    for invalid in [
        Camera3dRequest {
            limits: [[0., 0.], [1., 2.], [1., 2.]],
            ..request
        },
        Camera3dRequest {
            limits: [[-f64::MAX, f64::MAX], [1., 2.], [1., 2.]],
            ..request
        },
        Camera3dRequest {
            limits: [[0., f64::from_bits(1)], [1., 2.], [1., 2.]],
            ..request
        },
        Camera3dRequest {
            box_aspect: [1., 0., 1.],
            ..request
        },
        Camera3dRequest {
            box_aspect: [f64::MAX, f64::MIN_POSITIVE, 1.],
            ..request
        },
        Camera3dRequest {
            elev_deg: f64::NAN,
            ..request
        },
        Camera3dRequest {
            roll_deg: f64::INFINITY,
            ..request
        },
        Camera3dRequest {
            zoom: 0.,
            ..request
        },
        Camera3dRequest {
            zoom: f64::MAX,
            ..request
        },
        Camera3dRequest {
            distance: -1.,
            ..request
        },
        Camera3dRequest {
            projection: Projection3d::Perspective { focal_length: 0. },
            ..request
        },
    ] {
        assert!(solve_camera3d(invalid).is_err(), "{invalid:?}");
    }
}

#[test]
fn translation_by_one_trillion_preserves_local_result() {
    for case in CASES {
        let local = solve_camera3d(case.request).unwrap();
        let shifted = solve_camera3d(Camera3dRequest {
            limits: case.request.limits.map(|range| range.map(|x| x + 1e12)),
            ..case.request
        })
        .unwrap();
        assert_eq!(shifted.data_origin(), local.data_origin().map(|x| x + 1e12));
        for point in case.points {
            close(
                shifted
                    .project_homogeneous(point.map(|x| x + 1e12))
                    .unwrap(),
                local.project_homogeneous(point).unwrap(),
                case.name,
            );
        }
    }
}

#[test]
fn divide_respects_explicit_w_boundary() {
    for w in [-1., 0., 0.125, f64::NAN, f64::INFINITY] {
        assert_eq!(divide_clip([1., 2., -3., w], 0.125), None);
    }
    for min_w in [-0.125, f64::NAN, f64::INFINITY] {
        assert_eq!(divide_clip([1., 2., -3., 0.25], min_w), None);
    }
    assert_eq!(divide_clip([f64::MAX, 2., -3., 0.25], 0.125), None);
    assert_eq!(
        divide_clip([1., 2., -3., 0.25], 0.125),
        Some([4., 8., -12.])
    );
}
