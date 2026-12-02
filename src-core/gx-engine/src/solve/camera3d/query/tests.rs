use super::*;
use crate::solve::camera3d::{Camera3dRequest, Projection3d, solve_camera3d};

type QueryCase = (
    f64,
    f64,
    bool,
    [[f64; 2]; 3],
    [[f64; 2]; 2],
    [[f64; 4]; 4],
    [[f64; 2]; 3],
);
include!("query_reference.rs");

fn request(limits: [[f64; 2]; 3], elev: f64, azim: f64, ortho: bool) -> Camera3dRequest {
    Camera3dRequest {
        limits,
        box_aspect: [4., 4., 3.],
        zoom: 1.,
        elev_deg: elev,
        azim_deg: azim,
        roll_deg: 0.,
        distance: 10.,
        projection: if ortho {
            Projection3d::Orthographic
        } else {
            Projection3d::Perspective { focal_length: 1. }
        },
    }
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 5e-12 * expected.abs().max(1.),
        "{actual} != {expected}"
    );
}

#[test]
fn matrix_and_endpoint_labels_match_fixed_matplotlib_reference() {
    assert_eq!(REFERENCE.len(), 24);
    for &(elev, azim, ortho, limits, bounds, expected_inverse, expected_positions) in REFERENCE {
        let camera = solve_camera3d(request(limits, elev, azim, ortho)).unwrap();
        let inverse = camera.inverse_matrix().unwrap();
        for (actual, expected) in inverse
            .iter()
            .flatten()
            .zip(expected_inverse.iter().flatten())
        {
            near(*actual, *expected);
        }
        let labels = [(10., 12.), (20., 25.), (900., 500.)]
            .map(|(width, height)| Some(DecorationMetrics3d { width, height }));
        let decorations =
            solve_axis_decorations3d(&camera, limits, bounds, [600., 400.], labels).unwrap();
        for axis in 0..3 {
            assert_eq!(decorations[axis].segment[0], limits.map(|pair| pair[0]));
            let position = decorations[axis].label_position.unwrap();
            for dim in 0..2 {
                near(position[dim], expected_positions[axis][dim]);
            }
            let endpoint = decorations[axis].segment[1];
            let clip = camera.project_homogeneous(endpoint).unwrap();
            let restored = camera
                .unproject(std::array::from_fn(|dim| clip[dim] / clip[3]))
                .unwrap();
            for dim in 0..3 {
                near(restored[dim], endpoint[dim]);
            }
        }
    }
}

#[test]
fn local_inverse_preserves_large_offsets_and_hidden_labels() {
    let limits = [[1e14, 1e14 + 10.], [-3., 8.], [5., -4.]];
    let camera = solve_camera3d(request(limits, 30., -60., false)).unwrap();
    let point = [1e14 + 3., 2., -1.];
    let clip = camera.project_homogeneous(point).unwrap();
    let actual = camera
        .unproject(std::array::from_fn(|dim| clip[dim] / clip[3]))
        .unwrap();
    assert!((actual[0] - point[0]).abs() <= 0.02);
    near(actual[1], point[1]);
    near(actual[2], point[2]);
    let output =
        solve_axis_decorations3d(&camera, limits, [[-0.1, 0.1]; 2], [600., 400.], [None; 3])
            .unwrap();
    assert!(output.iter().all(|axis| axis.label_position.is_none()));
    assert!(camera.unproject([f64::NAN, 0., 0.]).is_err());
    assert!(inverse([[0.; 4]; 4]).is_err());
}

#[test]
fn invalid_decoration_inputs_are_refused() {
    let limits = [[0., 1.]; 3];
    let camera = solve_camera3d(request(limits, 30., -60., true)).unwrap();
    assert!(
        solve_axis_decorations3d(&camera, limits, [[0., 0.]; 2], [600., 400.], [None; 3]).is_err()
    );
    assert!(
        solve_axis_decorations3d(&camera, limits, [[-0.1, 0.1]; 2], [0., 400.], [None; 3]).is_err()
    );
    assert!(
        solve_axis_decorations3d(
            &camera,
            limits,
            [[-0.1, 0.1]; 2],
            [600., 400.],
            [Some(DecorationMetrics3d {
                width: f64::NAN,
                height: 1.
            }); 3]
        )
        .is_err()
    );
}
