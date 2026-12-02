//! Projected pointer and rectangle geometry, independent of Python events.
use super::NavigationError;

/// Map a point between display pixels and the standard projected pseudo-view.
pub fn viewport_point(
    point: [f64; 2],
    bbox: [f64; 4],
    projected: [f64; 4],
    inverse: bool,
) -> Result<[f64; 2], NavigationError> {
    let mut result = [0.; 2];
    for axis in 0..2 {
        let (source, target) = if inverse {
            (bbox, projected)
        } else {
            (projected, bbox)
        };
        let scale = (target[axis + 2] - target[axis]) / (source[axis + 2] - source[axis]);
        result[axis] = point[axis] * scale + (target[axis] - source[axis] * scale);
    }
    if !result.into_iter().all(f64::is_finite) {
        return Err(NavigationError::Parameter("viewport"));
    }
    Ok(result)
}
/// Solved toolbar rectangle metadata consumed in standard pan-then-zoom order.
#[derive(Clone, Copy, Debug)]
pub struct RectangleZoom {
    /// Selected rectangle center in physical pixels.
    pub center: [f64; 2],
    /// Current Axes center in physical pixels.
    pub axes_center: [f64; 2],
    /// Uniform view-frame zoom factor.
    pub factor: f64,
}
/// Sort and clip a toolbar rectangle, honoring one-coordinate mode constraints.
pub fn rectangle_zoom(
    mut selection: [f64; 4],
    bbox: [f64; 4],
    constraint: super::AxisConstraint,
    out: bool,
) -> Result<RectangleZoom, NavigationError> {
    if !selection.into_iter().chain(bbox).all(f64::is_finite)
        || bbox[2] <= bbox[0]
        || bbox[3] <= bbox[1]
    {
        return Err(NavigationError::Parameter("zoom rectangle"));
    }
    match constraint {
        super::AxisConstraint::X => {
            selection[1] = bbox[1];
            selection[3] = bbox[3];
        }
        super::AxisConstraint::Y => {
            selection[0] = bbox[0];
            selection[2] = bbox[2];
        }
        super::AxisConstraint::Both => {}
    }
    for axis in 0..2 {
        let low = selection[axis]
            .min(selection[axis + 2])
            .clamp(bbox[axis], bbox[axis + 2]);
        let high = selection[axis]
            .max(selection[axis + 2])
            .clamp(bbox[axis], bbox[axis + 2]);
        selection[axis] = low;
        selection[axis + 2] = high;
    }
    let scale = ((selection[2] - selection[0]) / (bbox[2] - bbox[0]))
        .max((selection[3] - selection[1]) / (bbox[3] - bbox[1]));
    Ok(RectangleZoom {
        center: [
            (selection[0] + selection[2]) / 2.,
            (selection[1] + selection[3]) / 2.,
        ],
        axes_center: [(bbox[0] + bbox[2]) / 2., (bbox[1] + bbox[3]) / 2.],
        factor: if out { scale.recip() } else { scale },
    })
}
