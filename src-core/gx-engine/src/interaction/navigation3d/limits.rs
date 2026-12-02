use super::NavigationError;
use crate::solve::scale::Scale;

/// Toolbar pan axis constraint in projected coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisConstraint {
    /// Both screen coordinates may move.
    Both,
    /// Horizontal motion only.
    X,
    /// Vertical motion only.
    Y,
}
/// Pure pan inputs; basis comes from the camera query used by this gesture.
#[derive(Clone, Copy, Debug)]
pub struct PanRequest {
    /// Current directed data ranges.
    pub limits: [[f64; 2]; 3],
    /// Built-in coordinate scales.
    pub scales: [Scale; 3],
    /// Current camera right/up/out basis, rows in data-axis order.
    pub basis: [[f64; 3]; 3],
    /// Standard normalized box aspect.
    pub box_aspect: [f64; 3],
    /// Current camera distance.
    pub distance: f64,
    /// Delta in projected view coordinates.
    pub delta: [f64; 2],
    /// Toolbar key constraint.
    pub constraint: AxisConstraint,
}

fn transformed(
    limits: [[f64; 2]; 3],
    scales: [Scale; 3],
) -> Result<[[f64; 2]; 3], NavigationError> {
    let mut result = [[0.0; 2]; 3];
    for axis in 0..3 {
        for side in 0..2 {
            result[axis][side] = scales[axis]
                .forward(limits[axis][side])
                .map_err(|_| NavigationError::Parameter("limits"))?;
        }
    }
    Ok(result)
}
fn restored(limits: [[f64; 2]; 3], scales: [Scale; 3]) -> Result<[[f64; 2]; 3], NavigationError> {
    let mut result = [[0.0; 2]; 3];
    for axis in 0..3 {
        for side in 0..2 {
            result[axis][side] = scales[axis]
                .inverse(limits[axis][side])
                .map_err(|_| NavigationError::Numeric)?;
        }
    }
    Ok(result)
}

/// Pan in the current view basis, preserving directed limits and scale semantics.
pub fn pan(r: PanRequest) -> Result<[[f64; 2]; 3], NavigationError> {
    if !r
        .basis
        .into_iter()
        .flatten()
        .chain(r.delta)
        .all(f64::is_finite)
        || !r.box_aspect.into_iter().all(|v| v.is_finite() && v > 0.0)
        || !r.distance.is_finite()
        || r.distance <= 0.0
    {
        return Err(NavigationError::Parameter("pan"));
    }
    let mut delta = r.delta;
    match r.constraint {
        AxisConstraint::X => delta[1] = 0.0,
        AxisConstraint::Y => delta[0] = 0.0,
        AxisConstraint::Both => {}
    }
    let mut limits = transformed(r.limits, r.scales)?;
    for (axis, range) in limits.iter_mut().enumerate() {
        let displacement = (-r.basis[0][axis] / r.box_aspect[axis] * r.distance) * delta[0]
            + (-r.basis[1][axis] / r.box_aspect[axis] * r.distance) * delta[1];
        let amount = (range[1] - range[0]) * displacement;
        *range = range.map(|value| value + amount);
    }
    restored(limits, r.scales)
}

/// Scale around each transformed-space range center. Negative factors preserve
/// the standard directed-range reversal behavior; nonfinite factors are refused.
pub fn scale_limits(
    limits: [[f64; 2]; 3],
    scales: [Scale; 3],
    factors: [f64; 3],
) -> Result<[[f64; 2]; 3], NavigationError> {
    if !factors.into_iter().all(f64::is_finite) {
        return Err(NavigationError::Parameter("zoom factor"));
    }
    let mut limits = transformed(limits, scales)?;
    for axis in 0..3 {
        let center = (limits[axis][1] + limits[axis][0]) / 2.0;
        let span = limits[axis][1] - limits[axis][0];
        limits[axis] = [
            center - span * factors[axis] / 2.0,
            center + span * factors[axis] / 2.0,
        ];
    }
    restored(limits, scales)
}

/// Convert anisotropic view-frame zoom to data-axis factors, including the
/// standard equal/equalxy/equalxz/equalyz constrained-axis rule.
pub fn zoom_in_view_basis(
    limits: [[f64; 2]; 3],
    scales: [Scale; 3],
    basis: [[f64; 3]; 3],
    mut factors: [f64; 3],
    equal_axes: [bool; 3],
) -> Result<[[f64; 2]; 3], NavigationError> {
    if !basis
        .into_iter()
        .flatten()
        .chain(factors)
        .all(f64::is_finite)
    {
        return Err(NavigationError::Parameter("zoom basis"));
    }
    let same = factors
        .into_iter()
        .all(|factor| (factor - factors[0]).abs() <= 1e-8 + 1e-5 * factors[0].abs());
    if !same {
        factors = std::array::from_fn(|axis| {
            (0..3)
                .map(|row| (basis[row][axis] * factors[row]).powi(2))
                .sum::<f64>()
                .sqrt()
        });
        if let Some(index) = (0..3).filter(|&axis| equal_axes[axis]).min_by(|&a, &b| {
            (factors[a] - 1.0)
                .abs()
                .total_cmp(&(factors[b] - 1.0).abs())
        }) {
            let factor = factors[index];
            for axis in 0..3 {
                if equal_axes[axis] {
                    factors[axis] = factor;
                }
            }
        }
    }
    scale_limits(limits, scales, factors)
}

/// Existing GX wheel policy. Nonfinite wheel input is ignored before mutation.
pub fn wheel_zoom(
    limits: [[f64; 2]; 3],
    scales: [Scale; 3],
    step: f64,
) -> Result<Option<[[f64; 2]; 3]>, NavigationError> {
    if !step.is_finite() {
        return Ok(None);
    }
    let factor = 1.1_f64.powf((-step).clamp(-20.0, 20.0));
    scale_limits(limits, scales, [factor; 3]).map(Some)
}
