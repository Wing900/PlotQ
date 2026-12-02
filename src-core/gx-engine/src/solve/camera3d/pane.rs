//! Standard hover-pane queries from accepted matrices and declared scaled limits.
use super::{Camera3dError, matrix};
/// Camera eye location in transformed data coordinates.
pub fn camera_location(
    limits: [[f64; 2]; 3],
    view_w: [f64; 3],
    distance: f64,
    aspect: [f64; 3],
    focal: f64,
) -> Result<[f64; 3], Camera3dError> {
    let focal = if focal == f64::INFINITY { 1e9 } else { focal };
    let result = std::array::from_fn(|axis| {
        (limits[axis][1] + limits[axis][0]) / 2.
            + view_w[axis] * distance * (limits[axis][1] - limits[axis][0]) / aspect[axis] * focal
    });
    if !result.into_iter().all(f64::is_finite) {
        return Err(Camera3dError::NonFiniteTransform);
    }
    Ok(result)
}
/// Nearest visible axis-pane intersection in transformed data coordinates.
pub fn pane_intersection(
    matrix: [[f64; 4]; 4],
    inverse: [[f64; 4]; 4],
    limits: [[f64; 2]; 3],
    bounds_reversed: [bool; 3],
    eye: [f64; 3],
    point: [f64; 2],
    focal: f64,
) -> Result<([f64; 3], usize), Camera3dError> {
    let z = if focal == f64::INFINITY {
        1.
    } else {
        -1. / focal
    };
    let projected = matrix::apply(inverse, [point[0], point[1], z, 1.]);
    let first: [f64; 3] = std::array::from_fn(|i| projected[i] / projected[3]);
    let vector: [f64; 3] = std::array::from_fn(|i| eye[i] - first[i]);
    let bounds: [[_; 2]; 3] = std::array::from_fn(|i| {
        if bounds_reversed[i] {
            [limits[i][1], limits[i][0]]
        } else {
            limits[i]
        }
    });
    let corners = [
        [0, 0, 0],
        [1, 0, 0],
        [1, 1, 0],
        [0, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [1, 1, 1],
        [0, 1, 1],
    ];
    let depths = corners.map(|corner| {
        let p = matrix::apply(
            matrix,
            [
                bounds[0][corner[0]],
                bounds[1][corner[1]],
                bounds[2][corner[2]],
                1.,
            ],
        );
        p[2] / p[3]
    });
    let planes = [
        [0, 3, 7, 4],
        [1, 2, 6, 5],
        [0, 1, 5, 4],
        [3, 2, 6, 7],
        [0, 1, 2, 3],
        [4, 5, 6, 7],
    ];
    let means = planes.map(|face| face.into_iter().map(|i| depths[i]).sum::<f64>() / 4.);
    let mut highs: [bool; 3] = std::array::from_fn(|i| means[2 * i] < means[2 * i + 1]);
    let equals: [bool; 3] =
        std::array::from_fn(|i| (means[2 * i] - means[2 * i + 1]).abs() <= f64::EPSILON);
    if equals.into_iter().filter(|equal| *equal).count() == 2 {
        if !equals[2] {
            highs = [true, true, highs[2]];
        } else if !equals[1] {
            highs = [true, highs[1], false];
        } else {
            highs = [highs[0], false, false];
        }
    }
    let scales: [f64; 3] = std::array::from_fn(|i| {
        let location = if highs[i] {
            limits[i][0].max(limits[i][1])
        } else {
            limits[i][0].min(limits[i][1])
        };
        if vector[i] == 0. {
            f64::INFINITY
        } else {
            (location - first[i]) / vector[i]
        }
    });
    let mut index = 0;
    for i in 1..3 {
        if scales[i].abs() < scales[index].abs() {
            index = i;
        }
    }
    let result = std::array::from_fn(|i| first[i] + scales[index] * vector[i]);
    if !result.into_iter().all(f64::is_finite) {
        return Err(Camera3dError::NonFiniteTransform);
    }
    Ok((result, index))
}

#[cfg(test)]
#[path="pane_reference_cases.rs"]
mod reference_cases;
