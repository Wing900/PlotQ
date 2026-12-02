//! Camera queries and fixed-corner axis decorations, independent of the frontend.
use super::{Camera3d, Camera3dError, matrix};

impl Camera3d {
    /// Inverse of the absolute data projection, for the public matrix query.
    /// For large data offsets use `unproject`, which inverts the local matrix.
    pub fn inverse_matrix(&self) -> Result<[[f64; 4]; 4], Camera3dError> {
        inverse(self.data_to_clip)
    }

    /// Convert divided projection coordinates back to absolute data coordinates.
    /// This query performs no publication and does not change camera revisions.
    pub fn unproject(&self, projected: [f64; 3]) -> Result<[f64; 3], Camera3dError> {
        if !projected.into_iter().all(f64::is_finite) {
            return Err(Camera3dError::NonFiniteTransform);
        }
        let local = matrix::apply(
            inverse(self.local_to_clip)?,
            [projected[0], projected[1], projected[2], 1.0],
        );
        if local[3] == 0.0 {
            return Err(Camera3dError::NonFiniteTransform);
        }
        let data = std::array::from_fn(|axis| local[axis] / local[3] + self.origin[axis]);
        if !data.into_iter().all(f64::is_finite) {
            return Err(Camera3dError::NonFiniteTransform);
        }
        Ok(data)
    }
}

// Scaled partial pivoting avoids a fixed absolute epsilon that would reject
// valid cameras with very small or very large directed data spans.
fn inverse(matrix: [[f64; 4]; 4]) -> Result<[[f64; 4]; 4], Camera3dError> {
    let mut rows = [[0.0; 8]; 4];
    let mut scales = [0.0_f64; 4];
    for row in 0..4 {
        rows[row][..4].copy_from_slice(&matrix[row]);
        rows[row][4 + row] = 1.0;
        scales[row] = matrix[row].into_iter().map(f64::abs).fold(0.0, f64::max);
        if scales[row] == 0.0 || !matrix[row].into_iter().all(f64::is_finite) {
            return Err(Camera3dError::NonFiniteTransform);
        }
    }
    for col in 0..4 {
        let pivot = (col..4)
            .max_by(|&a, &b| {
                (rows[a][col].abs() / scales[a]).total_cmp(&(rows[b][col].abs() / scales[b]))
            })
            .ok_or(Camera3dError::NonFiniteTransform)?;
        rows.swap(col, pivot);
        scales.swap(col, pivot);
        let divisor = rows[col][col];
        if divisor == 0.0 || !divisor.is_finite() {
            return Err(Camera3dError::NonFiniteTransform);
        }
        for value in &mut rows[col] {
            *value /= divisor;
        }
        let normalized = rows[col];
        for (row, values) in rows.iter_mut().enumerate() {
            if row == col {
                continue;
            }
            let weight = values[col];
            for (value, basis) in values.iter_mut().zip(normalized) {
                *value -= weight * basis;
            }
        }
    }
    let result: [[f64; 4]; 4] = rows.map(|row| std::array::from_fn(|col| row[col + 4]));
    if !result.iter().flatten().all(|value| value.is_finite()) {
        return Err(Camera3dError::NonFiniteTransform);
    }
    Ok(result)
}

/// Native text metrics for the existing fixed-corner 3D endpoint label contract.
#[derive(Clone, Copy, Debug)]
pub struct DecorationMetrics3d {
    /// Shaped text width in physical pixels.
    pub width: f64,
    /// Shaped text height in physical pixels.
    pub height: f64,
}

/// One independent axis segment and optional bottom-left label baseline.
#[derive(Clone, Copy, Debug)]
pub struct AxisDecoration3d {
    /// Directed data-space endpoints; the first corner is shared by all axes.
    pub segment: [[f64; 3]; 2],
    /// Label position, absent when this label is hidden or has no text.
    pub label_position: Option<[f64; 2]>,
}

/// Solve the product's fixed-corner triad and labels using native camera/text
/// outputs. `bounds` are projected coordinates at the full target edges;
/// clipping the view must not change these bounds or the projection.
pub fn solve_axis_decorations3d(
    camera: &Camera3d,
    limits: [[f64; 2]; 3],
    bounds: [[f64; 2]; 2],
    target: [f64; 2],
    labels: [Option<DecorationMetrics3d>; 3],
) -> Result<[AxisDecoration3d; 3], Camera3dError> {
    if !target.into_iter().all(|v| v.is_finite() && v > 0.0)
        || !bounds
            .into_iter()
            .all(|[lo, hi]| lo.is_finite() && hi.is_finite() && hi > lo)
        || !limits
            .into_iter()
            .all(|[lo, hi]| lo.is_finite() && hi.is_finite() && hi != lo)
    {
        return Err(Camera3dError::InvalidParameter {
            field: "decoration_bounds",
        });
    }
    let origin = limits.map(|range| range[0]);
    let mut result = [AxisDecoration3d {
        segment: [origin; 2],
        label_position: None,
    }; 3];
    for axis in 0..3 {
        let mut endpoint = origin;
        endpoint[axis] = limits[axis][1];
        result[axis].segment[1] = endpoint;
        let Some(metrics) = labels[axis] else {
            continue;
        };
        if ![metrics.width, metrics.height]
            .into_iter()
            .all(|v| v.is_finite() && v >= 0.0)
        {
            return Err(Camera3dError::InvalidParameter {
                field: "decoration_metrics",
            });
        }
        let clip = camera
            .project_homogeneous(endpoint)
            .ok_or(Camera3dError::NonFiniteTransform)?;
        if clip[3] == 0.0 {
            return Err(Camera3dError::NonFiniteTransform);
        }
        let position: [f64; 2] = std::array::from_fn(|dim| {
            (clip[dim] / clip[3] - bounds[dim][0]) / (bounds[dim][1] - bounds[dim][0]) * target[dim]
        });
        if !position.into_iter().all(f64::is_finite) {
            return Err(Camera3dError::NonFiniteTransform);
        }
        result[axis].label_position = Some([
            (position[0] + 6.0).clamp(2.0, (target[0] - metrics.width - 2.0).max(2.0)),
            (position[1] + 6.0).clamp(
                metrics.height + 2.0,
                (target[1] - metrics.height - 2.0).max(metrics.height + 2.0),
            ),
        ]);
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
