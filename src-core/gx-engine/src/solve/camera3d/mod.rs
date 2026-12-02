//! Device-independent f64 camera for linear mplot3d axes (Z vertical).

mod matrix;
pub mod pane;
pub mod standard;
mod query;
mod viewport;
pub use viewport::{Viewport3d, solve_viewport3d, zoom_from_box_aspect};

pub use query::{AxisDecoration3d, DecorationMetrics3d, solve_axis_decorations3d};

use matrix::{Matrix, apply, mul};

#[derive(Debug, Clone, Copy, PartialEq)]
/// Projection convention for the compatibility camera.
pub enum Projection3d {
    /// Constant homogeneous w.
    Orthographic,
    /// Perspective with a positive focal length.
    Perspective {
        /// Focal length in normalized projection units.
        focal_length: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
/// Linear-axis camera inputs before view normalization.
pub struct Camera3dRequest {
    /// Directed limits; a descending pair reverses the axis.
    pub limits: [[f64; 2]; 3],
    /// Positive box aspect ratios in x, y, z order.
    pub box_aspect: [f64; 3],
    /// Positive scale applied to the normalized box aspect.
    pub zoom: f64,
    /// Elevation above the xy plane in degrees.
    pub elev_deg: f64,
    /// Azimuth around the z axis in degrees.
    pub azim_deg: f64,
    /// Camera roll in degrees.
    pub roll_deg: f64,
    /// Eye distance in normalized box coordinates.
    pub distance: f64,
    /// Requested projection model.
    pub projection: Projection3d,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// A camera cannot be represented in the supported domain.
pub enum Camera3dError {
    /// Non-finite or zero directed span.
    InvalidLimits {
        /// Zero-based coordinate axis.
        axis: usize,
    },
    /// Invalid camera input.
    InvalidParameter {
        /// Name of the rejected field.
        field: &'static str,
    },
    /// The camera basis cannot be normalized.
    DegenerateBasis,
    /// A derived transform exceeds the numerical support domain.
    NonFiniteTransform,
}

/// Row-major matrices multiplying column vectors. Clip z/w is a Matplotlib
/// projection quantity, not WebGPU depth.
#[derive(Debug, Clone, Copy)]
pub struct Camera3d {
    origin: [f64; 3],
    world: Matrix,
    view: Matrix,
    projection: Matrix,
    data_to_clip: Matrix,
    local_to_clip: Matrix,
}

impl Camera3d {
    /// Map projected bounds to the canonical ±0.125 native scene viewport.
    /// Only X/Y rows change; homogeneous W and depth ordering stay intact.
    pub fn with_projected_bounds(mut self, bounds: [[f64; 2]; 2]) -> Result<Self, Camera3dError> {
        for (axis, [lo, hi]) in bounds.into_iter().enumerate() {
            let scale = 0.25 / (hi - lo);
            let offset = -0.125 - lo * scale;
            if !lo.is_finite()
                || !hi.is_finite()
                || hi <= lo
                || !scale.is_finite()
                || scale <= 0.
                || !offset.is_finite()
            {
                return Err(Camera3dError::InvalidParameter {
                    field: "projected_bounds",
                });
            }
            for matrix in [&mut self.data_to_clip, &mut self.local_to_clip] {
                let weights = matrix[3];
                for (value, weight) in matrix[axis].iter_mut().zip(weights) {
                    *value = scale * *value + offset * weight;
                }
            }
        }
        if !self
            .data_to_clip
            .into_iter()
            .chain(self.local_to_clip)
            .flatten()
            .all(f64::is_finite)
        {
            return Err(Camera3dError::NonFiniteTransform);
        }
        Ok(self)
    }

    /// Maps absolute data coordinates to normalized box coordinates.
    pub fn world_matrix(&self) -> [[f64; 4]; 4] {
        self.world
    }
    /// Maps box coordinates to eye coordinates.
    pub fn view_matrix(&self) -> [[f64; 4]; 4] {
        self.view
    }
    /// Maps eye coordinates to Matplotlib homogeneous coordinates.
    pub fn projection_matrix(&self) -> [[f64; 4]; 4] {
        self.projection
    }
    /// Expanded data matrix for comparison with the reference. For large
    /// offsets, prefer `project_homogeneous` or the local matrix.
    pub fn data_to_clip_matrix(&self) -> [[f64; 4]; 4] {
        self.data_to_clip
    }
    /// Origin subtracted from data coordinates before local projection.
    pub fn data_origin(&self) -> [f64; 3] {
        self.origin
    }
    /// Maps data coordinates relative to `data_origin` to clip coordinates.
    pub fn local_to_clip_matrix(&self) -> [[f64; 4]; 4] {
        self.local_to_clip
    }
    /// Preserve signed w and defer all clipping and perspective division.
    pub fn project_homogeneous(&self, point: [f64; 3]) -> Option<[f64; 4]> {
        let local = std::array::from_fn::<_, 3, _>(|i| point[i] - self.origin[i]);
        if !local.into_iter().all(f64::is_finite) {
            return None;
        }
        let clip = apply(self.local_to_clip, [local[0], local[1], local[2], 1.0]);
        clip.into_iter().all(f64::is_finite).then_some(clip)
    }
}

/// Divide only on the supported side of the caller's w guard. This does not
/// define a clip plane or determine visibility.
pub fn divide_clip(clip: [f64; 4], min_w: f64) -> Option<[f64; 3]> {
    if !min_w.is_finite()
        || min_w < 0.0
        || !clip.into_iter().all(f64::is_finite)
        || clip[3] <= min_w
    {
        return None;
    }
    let divided = std::array::from_fn(|i| clip[i] / clip[3]);
    divided.into_iter().all(f64::is_finite).then_some(divided)
}

/// Validate inputs and solve the device-independent camera.
pub fn solve_camera3d(request: Camera3dRequest) -> Result<Camera3d, Camera3dError> {
    let positive = |x: f64| x.is_finite() && x > 0.0;
    for (field, valid) in [
        ("box_aspect", request.box_aspect.into_iter().all(positive)),
        ("zoom", positive(request.zoom)),
        ("distance", positive(request.distance)),
        ("elev_deg", request.elev_deg.is_finite()),
        ("azim_deg", request.azim_deg.is_finite()),
        ("roll_deg", request.roll_deg.is_finite()),
        (
            "focal_length",
            match request.projection {
                Projection3d::Orthographic => true,
                Projection3d::Perspective { focal_length } => positive(focal_length),
            },
        ),
    ] {
        if !valid {
            return Err(Camera3dError::InvalidParameter { field });
        }
    }
    let origin = request.limits.map(|[first, _]| first);
    let aspect = matrix::box_aspect(request.box_aspect, request.zoom);
    if !aspect.into_iter().all(positive) {
        return Err(Camera3dError::NonFiniteTransform);
    }
    let mut local_world = matrix::IDENTITY;
    let mut world = matrix::IDENTITY;
    for (axis, [first, last]) in request.limits.into_iter().enumerate() {
        let span = last - first;
        if !span.is_finite() || span == 0.0 {
            return Err(Camera3dError::InvalidLimits { axis });
        }
        let scale = aspect[axis] / span;
        if !scale.is_finite() || scale == 0.0 {
            return Err(Camera3dError::NonFiniteTransform);
        }
        local_world[axis][axis] = scale;
        world[axis][axis] = scale;
        world[axis][3] = -first * scale;
    }
    let (view, projection) = matrix::view_projection(request, aspect)?;
    let data_to_clip = mul(projection, mul(view, world));
    let local_to_clip = mul(projection, mul(view, local_world));
    if ![world, view, projection, data_to_clip, local_to_clip]
        .into_iter()
        .flatten()
        .flatten()
        .all(f64::is_finite)
    {
        return Err(Camera3dError::NonFiniteTransform);
    }
    Ok(Camera3d {
        origin,
        world,
        view,
        projection,
        data_to_clip,
        local_to_clip,
    })
}
