use super::{OwnedPathGeometry, PathGeometryError};
#[test]
fn owned_curve_and_close_dummy() {
    let mut points = vec![[0., 0.], [0.5, 1.], [1., 0.], [f64::NAN; 2]];
    let path = OwnedPathGeometry::new(&points, Some(&[1, 3, 3, 79])).expect("coded quadratic");
    points[0] = [99.; 2];
    let flat = path.flatten([100.; 2], 0.1).expect("flatten");
    assert_eq!(flat.rings.len(), 1);
    assert!(flat.rings[0].closed);
    assert_eq!(flat.rings[0].points[0], [0.; 2]);
    assert_eq!(flat.rings[0].points.last(), Some(&[1., 0.]));
    assert!(flat.rings[0].points.len() > 8);
    assert!(flat.rings[0].points.iter().all(|p| p[1] <= 0.5));
}
#[test]
fn stop_preserves_open_subpath_and_ignores_suffix() {
    let path = OwnedPathGeometry::new(
        &[[0., 0.], [1., 0.], [f64::NAN; 2], [f64::INFINITY; 2]],
        Some(&[1, 2, 0, 2]),
    )
    .expect("stop");
    let flat = path.flatten([1.; 2], 0.1).expect("flat");
    assert_eq!(flat.rings[0].points, vec![[0., 0.], [1., 0.]]);
    assert!(!flat.rings[0].closed);
}
#[test]
fn closing_then_line_resumes_from_subpath_origin() {
    let path = OwnedPathGeometry::new(
        &[[0., 0.], [1., 0.], [f64::NAN; 2], [2., 0.]],
        Some(&[1, 2, 79, 2]),
    )
    .expect("path");
    let flat = path.flatten([1.; 2], 0.1).expect("flat");
    assert_eq!(flat.rings.len(), 2);
    assert!(flat.rings[0].closed);
    assert!(!flat.rings[1].closed);
    assert_eq!(flat.rings[1].points, vec![[0., 0.], [2., 0.]]);
}
#[test]
fn malformed_commands_and_nonfinite_are_typed() {
    assert!(matches!(
        OwnedPathGeometry::new(&[[0.; 2]], Some(&[3])),
        Err(PathGeometryError::Invalid(_))
    ));
    assert!(matches!(
        OwnedPathGeometry::new(&[[0.; 2]], Some(&[79])),
        Err(PathGeometryError::Invalid(_))
    ));
    assert!(matches!(
        OwnedPathGeometry::new(&[[f64::NAN; 2]], None),
        Err(PathGeometryError::Invalid("nonfinite path control"))
    ));
    assert!(matches!(
        OwnedPathGeometry::new(&[[0.; 2]], Some(&[])),
        Err(PathGeometryError::Invalid("path code length"))
    ));
}
#[test]
fn scale_error_budget_and_empty_path() {
    let path = OwnedPathGeometry::new(&[], None).expect("empty");
    assert!(
        path.flatten([-1., 2.], 0.1)
            .expect("signed")
            .rings
            .is_empty()
    );
    assert!(matches!(
        path.flatten([0., 1.], 0.1),
        Err(PathGeometryError::Invalid("path scale/error budget"))
    ));
    assert!(path.flatten([1.; 2], 0.).is_err());
    assert!(path.flatten([1.; 2], f64::NAN).is_err());
}
#[cfg(feature = "gpu-fill")]
#[test]
fn fill_wrapper_preserves_existing_errors_and_outline_bytes() {
    use crate::render::primitives::fill::{FillError, OwnedPath};
    let points = [[0., 0.], [1., 0.], [0., 1.], [0., 0.]];
    let codes = [1, 2, 2, 79];
    let shared = OwnedPathGeometry::new(&points, Some(&codes))
        .expect("shared")
        .flatten([10.; 2], 0.1)
        .expect("flat");
    let fill = OwnedPath::new(&points, Some(&codes))
        .expect("fill")
        .flatten([10.; 2], 0.1)
        .expect("flat");
    assert_eq!(
        shared.outline_points().expect("outline"),
        fill.outline_points().expect("outline")
    );
    assert!(matches!(
        OwnedPath::new(&points, Some(&codes[..2])),
        Err(FillError::Invalid("path code length"))
    ));
}
