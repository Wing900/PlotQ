//! Native conversion of raw Matplotlib viewport/camera declarations.
use super::Camera3dError;

/// Solved full-target projection and independent Axes scissor.
#[derive(Clone, Copy, Debug)]
pub struct Viewport3d {
    /// Projected coordinates at the complete render target edges.
    pub bounds: [[f64; 2]; 2],
    /// Top-left physical-pixel Axes scissor, clipped to the render target.
    pub clip: [u32; 4],
    /// Whether the unclipped Axes overlaps the render target.
    pub on_target: bool,
}

/// Recover zoom from the normalized box-aspect value held by standard Axes3D.
pub fn zoom_from_box_aspect(aspect: [f64; 3]) -> Result<f64, Camera3dError> {
    if !aspect
        .into_iter()
        .all(|value| value.is_finite() && value > 0.0)
    {
        return Err(Camera3dError::InvalidParameter {
            field: "box_aspect",
        });
    }
    let norm = aspect
        .into_iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    let zoom = norm / (1.829_464_072_162_043_4 * 25.0 / 24.0);
    if !zoom.is_finite() || zoom <= 0.0 {
        return Err(Camera3dError::InvalidParameter { field: "zoom" });
    }
    Ok(zoom)
}

/// Convert raw bottom-left Axes bounds and projected view limits to the native
/// full-frame mapping. Clipping never changes projection or label coordinates.
pub fn solve_viewport3d(
    axes: [f64; 4],
    projected: [f64; 4],
    target: [u32; 2],
) -> Result<Viewport3d, Camera3dError> {
    if target.contains(&0)
        || !axes.into_iter().chain(projected).all(f64::is_finite)
        || axes[2] <= axes[0]
        || axes[3] <= axes[1]
        || projected[2] <= projected[0]
        || projected[3] <= projected[1]
    {
        return Err(Camera3dError::InvalidParameter { field: "viewport" });
    }
    let bounds = std::array::from_fn(|axis| {
        let scale = (projected[axis + 2] - projected[axis]) / (axes[axis + 2] - axes[axis]);
        [
            projected[axis] - axes[axis] * scale,
            projected[axis] + (f64::from(target[axis]) - axes[axis]) * scale,
        ]
    });
    if !bounds.iter().flatten().all(|value| value.is_finite()) {
        return Err(Camera3dError::NonFiniteTransform);
    }
    let width = f64::from(target[0]);
    let height = f64::from(target[1]);
    let left = axes[0].floor().clamp(0.0, width) as u32;
    let right = axes[2].ceil().clamp(0.0, width) as u32;
    let top = (height - axes[3]).floor().clamp(0.0, height) as u32;
    let bottom = (height - axes[1]).ceil().clamp(0.0, height) as u32;
    Ok(Viewport3d {
        bounds,
        clip: [left, top, right - left, bottom - top],
        on_target: axes[2] > 0.0 && axes[0] < width && axes[3] > 0.0 && axes[1] < height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unclipped_projection_is_independent_of_scissor() {
        let viewport = solve_viewport3d(
            [-100.25, 20.5, 300.75, 220.5],
            [-0.1, -0.2, 0.1, 0.2],
            [600, 400],
        )
        .unwrap();
        assert_eq!(viewport.clip, [0, 179, 301, 201]);
        assert!(viewport.on_target);
        assert!((viewport.bounds[0][0] - (-0.1 + 100.25 / 401.0 * 0.2)).abs() < 1e-15);
        let outside =
            solve_viewport3d([700., 0., 800., 100.], [-0.1, -0.1, 0.1, 0.1], [600, 400]).unwrap();
        assert_eq!(outside.clip, [600, 300, 0, 100]);
        assert!(!outside.on_target);
    }

    #[test]
    fn normalized_aspect_zoom_and_invalid_viewport() {
        let aspect = [1.0, 2.0, 3.0];
        let zoom = zoom_from_box_aspect(aspect).unwrap();
        assert!((zoom - 14.0_f64.sqrt() / (1.829_464_072_162_043_4 * 25.0 / 24.0)).abs() < 1e-15);
        assert!(zoom_from_box_aspect([1., 0., 1.]).is_err());
        assert!(solve_viewport3d([0.; 4], [-0.1, -0.1, 0.1, 0.1], [600, 400]).is_err());
    }
}
