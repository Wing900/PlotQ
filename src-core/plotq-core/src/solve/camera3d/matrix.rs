//! Matplotlib 3.11.2 convention reference: `Axes3D::{get_proj,
//! _calc_view_axes,set_box_aspect}` and `proj3d` (upstream PSF-based license).
//! Independent Rust implementation; reference revision is recorded by the oracle.

use super::{Camera3dError, Camera3dRequest, Projection3d};

pub(super) type Matrix = [[f64; 4]; 4];
type Vec3 = [f64; 3];

pub(super) const IDENTITY: Matrix = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];

pub(super) fn mul(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..4).map(|k| a[i][k] * b[k][j]).sum()))
}

pub(super) fn apply(a: Matrix, v: [f64; 4]) -> [f64; 4] {
    a.map(|row| row.into_iter().zip(v).map(|(x, y)| x * y).sum())
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| {
        let j = (i + 1) % 3;
        let k = (i + 2) % 3;
        a[j] * b[k] - a[k] * b[j]
    })
}

fn unit(v: Vec3) -> Result<Vec3, Camera3dError> {
    let norm = v[0].hypot(v[1]).hypot(v[2]);
    if !norm.is_finite() || norm == 0.0 {
        return Err(Camera3dError::DegenerateBasis);
    }
    Ok(v.map(|x| x / norm))
}

fn angle_deg(a: f64) -> f64 {
    let wrapped = a.rem_euclid(360.0);
    if wrapped > 180.0 {
        wrapped - 360.0
    } else {
        wrapped
    }
}

pub(super) fn box_aspect(aspect: Vec3, zoom: f64) -> Vec3 {
    let largest = aspect.into_iter().fold(0.0, f64::max);
    let ratios = aspect.map(|x| x / largest);
    let norm = dot(ratios, ratios).sqrt();
    let size = (1.829_464_072_162_043_4 * 25.0 / 24.0) * zoom;
    ratios.map(|x| (x / norm) * size)
}

pub(super) fn view_projection(
    r: Camera3dRequest,
    aspect: Vec3,
) -> Result<(Matrix, Matrix), Camera3dError> {
    let elev = angle_deg(r.elev_deg);
    let (se, ce) = elev.to_radians().sin_cos();
    let (sa, ca) = angle_deg(r.azim_deg).to_radians().sin_cos();
    let direction = [ce * ca, ce * sa, se];
    let center = aspect.map(|x| x * 0.5);
    let d = r.distance;
    // Derive the offset directly, avoiding a loss of direction when the
    // eye-to-center distance is small relative to the world-box center.
    let w = unit(direction)?;
    let right = unit(cross([0., 0., if elev.abs() > 90. { -1. } else { 1. }], w))?;
    let up = cross(w, right);
    let (sr, cr) = (-angle_deg(r.roll_deg)).to_radians().sin_cos();
    let u = std::array::from_fn(|i| cr * right[i] + sr * up[i]);
    let v = std::array::from_fn(|i| cr * up[i] - sr * right[i]);
    let (eye_distance, projection) = match r.projection {
        Projection3d::Orthographic => (
            d,
            [
                [2., 0., 0., 0.],
                [0., 2., 0., 0.],
                [0., 0., -2., 0.],
                [0., 0., 0., 2. * d],
            ],
        ),
        Projection3d::Perspective { focal_length: f } => (
            d * f,
            [
                [f, 0., 0., 0.],
                [0., f, 0., 0.],
                [0., 0., 0., -d],
                [0., 0., -1., 0.],
            ],
        ),
    };
    if !eye_distance.is_finite() || eye_distance == 0.0 {
        return Err(Camera3dError::NonFiniteTransform);
    }
    let eye = std::array::from_fn(|i| center[i] + eye_distance * direction[i]);
    let mut view = IDENTITY;
    for (row, basis) in view.iter_mut().zip([u, v, w]) {
        *row = [basis[0], basis[1], basis[2], -dot(basis, eye)];
    }
    Ok((view, projection))
}
