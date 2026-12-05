use super::*;
fn square(r: f64, reverse: bool) -> Vec<Point> {
    let mut p = vec![[-r, -r], [r, -r], [r, r], [-r, r]];
    if reverse {
        p.reverse();
    }
    p
}
fn mesh_area(m: &FillMesh) -> f64 {
    m.indices
        .chunks_exact(3)
        .map(|t| {
            let a = m.points[t[0] as usize];
            let b = m.points[t[1] as usize];
            let c = m.points[t[2] as usize];
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5
        })
        .sum()
}
#[test]
fn holes_islands_order_and_nonzero() {
    let outer = square(3., false);
    let hole = square(2., true);
    let island = square(1., false);
    for rings in [
        vec![outer.clone(), hole.clone(), island.clone()],
        vec![island, hole, outer],
    ] {
        assert_eq!(mesh_area(&FillMesh::compound(&rings).unwrap()), 24.);
    }
    assert_eq!(
        mesh_area(&FillMesh::compound(&[square(3., false), square(2., false)]).unwrap()),
        36.
    );
    assert_eq!(
        mesh_area(&FillMesh::compound(&[square(3., true), square(2., false)]).unwrap()),
        20.
    );
}
#[test]
fn disconnected_islands() {
    let a = square(1., false);
    let b = a.iter().map(|p| [p[0] + 4., p[1]]).collect();
    assert_eq!(mesh_area(&FillMesh::compound(&[a, b]).unwrap()), 8.);
}
#[test]
fn crossing_touching_rejected() {
    let a = square(1., false);
    for shift in [1., 2.] {
        let b = a.iter().map(|p| [p[0] + shift, p[1]]).collect();
        assert!(FillMesh::compound(&[a.clone(), b]).is_err());
    }
}
#[test]
fn codes_dummy_stop_and_empty() {
    let p = OwnedPath::new(
        &[[0., 0.], [1., 0.], [0., 1.], [f64::NAN; 2], [f64::NAN; 2]],
        Some(&[1, 2, 2, 79, 0]),
    )
    .unwrap();
    assert_eq!(
        mesh_area(&p.flatten([100., 100.], 0.1).unwrap().fill_mesh().unwrap()),
        0.5
    );
    assert_eq!(
        OwnedPath::new(&[], None)
            .unwrap()
            .flatten([1., 1.], 0.1)
            .unwrap()
            .rings
            .len(),
        0
    );
}
#[test]
fn malformed_groups_and_nonfinite_rejected() {
    for codes in [&[1, 4, 4][..], &[1, 3, 2], &[2, 2, 2], &[1, 6, 2]] {
        assert!(OwnedPath::new(&[[0., 0.]; 3], Some(codes)).is_err());
    }
    assert!(OwnedPath::new(&[[f64::NAN, 0.]], None).is_err());
}
#[test]
fn cubic_loop_and_collinear_overshoot() {
    for p in [
        [[0., 0.], [1., 1.], [-1., 1.], [0., 0.]],
        [[0., 0.], [3., 0.], [-2., 0.], [1., 0.]],
    ] {
        let path = OwnedPath::new(&p, Some(&[1, 4, 4, 4])).unwrap();
        let flat = path.flatten([100., 100.], 0.1).unwrap();
        assert!(flat.rings[0].points.len() > 3);
    }
}
#[test]
fn quadratic_scale_and_signed_view() {
    let p = OwnedPath::new(&[[0., 0.], [1., 2.], [2., 0.]], Some(&[1, 3, 3])).unwrap();
    let a = p.flatten([100., 50.], 0.1).unwrap();
    let b = p.flatten([-100., -50.], 0.1).unwrap();
    assert_eq!(a.rings[0].points, b.rings[0].points);
    assert!(p.flatten([1000., 500.], 0.1).unwrap().rings[0].points.len() > a.rings[0].points.len());
}
#[test]
fn closed_outline_seam_preserves_corners() {
    let p = OwnedPath::new(
        &[[0., 0.], [1., 0.], [1., 1.], [0., 0.]],
        Some(&[1, 2, 2, 79]),
    )
    .unwrap();
    let flat = p.flatten([1., 1.], 0.1).unwrap();
    assert_eq!(
        flat.outline_points().unwrap(),
        vec![[0.5, 0.], [1., 0.], [1., 1.], [0., 0.], [0.5, 0.]]
    );
}
#[test]
fn invalid_scale_and_error() {
    let p = OwnedPath::new(&[[0., 0.]], None).unwrap();
    assert!(p.flatten([0., 1.], 0.1).is_err());
    assert!(p.flatten([1., 1.], 0.).is_err());
}

#[test]
fn translation_must_not_collapse_distinct_contour_vertices() {
    let p = vec![
        [-1., -1.],
        [1., -1.],
        [1., 1.],
        [1e-17, 1.],
        [0., 1.],
        [-1., 1.],
    ];
    assert_eq!(mesh_area(&FillMesh::polygon(&p).unwrap()), 4.);
}
