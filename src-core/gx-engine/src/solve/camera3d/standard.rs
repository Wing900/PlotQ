//! Standard Axes3D query conventions: scale declarations and vertical-axis permutation.
use super::{Camera3dError, Camera3dRequest, Projection3d, solve_camera3d, zoom_from_box_aspect};
use crate::solve::scale::builtin::BuiltinTransform;

/// Raw current standard Artist state; never an accepted-frame snapshot.
#[derive(Clone, Copy, Debug)]
pub struct StandardCamera3dRequest {
    /// Directed raw data limits in XYZ order.
    pub limits: [[f64; 2]; 3],
    /// Independent built-in scale declarations in XYZ order.
    pub scales: [BuiltinTransform; 3],
    /// Standard stored `_box_aspect`, before rolling to the vertical axis.
    pub stored_box_aspect: [f64; 3],
    /// Vertical coordinate index (0=X, 1=Y, 2=Z).
    pub vertical_axis: usize,
    /// Elevation, azimuth and roll in degrees.
    pub angles: [f64; 3],
    /// Positive eye distance.
    pub distance: f64,
    /// Perspective/orthographic projection declaration.
    pub projection: Projection3d,
}
/// Device-independent standard query; publication belongs to the caller.
#[derive(Clone, Copy, Debug)]
pub struct StandardCamera3dQuery {
    /// Matrix in the original XYZ scaled-data coordinate order.
    pub matrix: [[f64; 4]; 4],
    /// Inverse matrix in original XYZ scaled-data order.
    pub inverse: [[f64; 4]; 4],
    /// Right/up/outward basis in original XYZ order.
    pub basis: [[f64; 3]; 3],
}
/// Normalize standard box aspect, including its storage permutation.
/// This setter accepts signed/zero aspect components as the standard setter does;
/// a later camera query validates its numerical camera domain separately.
pub fn normalize_box_aspect(
    aspect: Option<[f64; 3]>,
    zoom: f64,
    vertical: usize,
) -> Result<[f64; 3], Camera3dError> {
    if zoom <= 0. || vertical > 2 {
        return Err(Camera3dError::InvalidParameter {
            field: "box aspect setter",
        });
    }
    let aspect = aspect.unwrap_or([4., 4., 3.]);
    let norm = aspect.into_iter().map(|v| v * v).sum::<f64>().sqrt();
    let factor = 1.829_464_072_162_043_4 * 25. / 24. * zoom / norm;
    let scaled = aspect.map(|v| v * factor);
    Ok(std::array::from_fn(|i| scaled[(i + vertical + 1) % 3]))
}
/// Solve all standard axis permutations through the single canonical camera.
pub fn solve_standard_camera3d(
    request: StandardCamera3dRequest,
) -> Result<StandardCamera3dQuery, Camera3dError> {
    let vertical = request.vertical_axis;
    if vertical > 2 {
        return Err(Camera3dError::InvalidParameter {
            field: "vertical axis",
        });
    }
    // canonical[i] = original[(i + vertical + 1) % 3].
    let original: [usize; 3] = std::array::from_fn(|i| (i + vertical + 1) % 3);
    let mut limits = [[0.; 2]; 3];
    for canonical in 0..3 {
        let axis = original[canonical];
        for (endpoint, output) in limits[canonical].iter_mut().enumerate() {
            *output = request.scales[axis]
                .forward(request.limits[axis][endpoint])
                .map_err(|_| Camera3dError::InvalidLimits { axis })?;
        }
    }
    let aspect = request.stored_box_aspect;
    let camera = solve_camera3d(Camera3dRequest {
        limits,
        box_aspect: aspect,
        zoom: zoom_from_box_aspect(aspect)?,
        elev_deg: request.angles[0],
        azim_deg: request.angles[1],
        roll_deg: request.angles[2],
        distance: request.distance,
        projection: request.projection,
    })?;
    let canonical = camera.data_to_clip_matrix();
    let canonical_inverse = camera.inverse_matrix()?;
    let view = camera.view_matrix();
    let mut result = StandardCamera3dQuery {
        matrix: canonical,
        inverse: canonical_inverse,
        basis: [[0.; 3]; 3],
    };
    for axis in 0..3 {
        for (output, source) in result.matrix.iter_mut().zip(canonical) {
            output[original[axis]] = source[axis];
        }
        result.inverse[original[axis]] = canonical_inverse[axis];
        for (output, source) in result.basis.iter_mut().zip(view) {
            output[original[axis]] = source[axis];
        }
    }
    Ok(result)
}

#[cfg(test)]
#[path = "standard_reference_cases.rs"]
mod reference_cases;
