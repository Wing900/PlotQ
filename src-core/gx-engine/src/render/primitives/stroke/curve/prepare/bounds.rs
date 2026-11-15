//! Conservative resident capacity planning; no CPU subdivision.
use super::{CurveCommand, CurveLimits, CurveTolerance, LineError, LineView, PreparedCurve};

impl PreparedCurve {
    pub(super) fn with_capacity(
        mut self,
        view: &LineView,
        limits: CurveLimits,
        tolerance: CurveTolerance,
    ) -> Result<Self, LineError> {
        self.tolerance_px = tolerance.max_error_px();
        self.max_depth = limits.max_subdivision_depth;
        self.max_segments_per_curve = limits.max_segments_per_curve;
        self.compute_bounds(view, limits, tolerance)?;
        Ok(self)
    }

    pub(super) fn compute_bounds(
        &mut self,
        view: &LineView,
        limits: CurveLimits,
        tolerance: CurveTolerance,
    ) -> Result<(), LineError> {
        let scale = view.scale();
        let mut bounds = Vec::new();
        bounds
            .try_reserve(self.commands.len())
            .map_err(|_| LineError::AllocationFailed)?;
        let mut capacity = 0_u64;
        for command in &self.commands {
            let bound = if command.is_line() {
                1
            } else {
                cubic_segment_bound(*command, scale, tolerance.max_error_px(), limits)?
            };
            capacity = capacity
                .checked_add(u64::from(bound))
                .and_then(|value| value.checked_add(if command.is_first() { 1 } else { 0 }))
                .ok_or(LineError::LimitExceeded {
                    resource: "curve points",
                    required: u64::MAX,
                    limit: u64::from(limits.max_points),
                })?;
            bounds.push(bound);
        }
        if capacity > u64::from(limits.max_points) || capacity > u64::from(u32::MAX) {
            return Err(LineError::LimitExceeded {
                resource: "curve points",
                required: capacity,
                limit: u64::from(limits.max_points),
            });
        }
        self.bounds = bounds;
        self.point_capacity = capacity as u32;
        self.capacity_scale = scale;
        self.tolerance_px = tolerance.max_error_px();
        Ok(())
    }
}

/// Conservative per-command leaf bound.
///
/// For a cubic with screen-space second differences `D0` and `D1`, the maximum
/// second derivative is at most `6 * max(|D0|, |D1|)`. Uniform subdivision into
/// `N` intervals has linear-interpolation error at most
/// `max|B''| / (8 N^2)`; the factor four below leaves room for the adaptive
/// bisection to concentrate leaves around cusps. The GPU count pass checks
/// this bound and suppresses the draw with a status flag if it is exceeded.
fn cubic_segment_bound(
    command: CurveCommand,
    scale: [f64; 2],
    tolerance_px: f64,
    limits: CurveLimits,
) -> Result<u32, LineError> {
    let p0 = [
        f64::from(command.p0[0]) * scale[0],
        f64::from(command.p0[1]) * scale[1],
    ];
    let p1 = [
        f64::from(command.p1[0]) * scale[0],
        f64::from(command.p1[1]) * scale[1],
    ];
    let p2 = [
        f64::from(command.p2[0]) * scale[0],
        f64::from(command.p2[1]) * scale[1],
    ];
    let p3 = [
        f64::from(command.p3[0]) * scale[0],
        f64::from(command.p3[1]) * scale[1],
    ];
    let d0 = [p2[0] - 2.0 * p1[0] + p0[0], p2[1] - 2.0 * p1[1] + p0[1]];
    let d1 = [p3[0] - 2.0 * p2[0] + p1[0], p3[1] - 2.0 * p2[1] + p1[1]];
    let max_d = d0[0].hypot(d0[1]).max(d1[0].hypot(d1[1]));
    if !max_d.is_finite() {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: f64::INFINITY,
            budget_px: limits.max_error_px,
        });
    }
    let max_second = 6.0 * max_d;
    let uniform = (max_second / (8.0 * tolerance_px)).sqrt().ceil();
    if !uniform.is_finite() {
        return Err(LineError::LimitExceeded {
            resource: "curve segments",
            required: u64::MAX,
            limit: u64::from(limits.max_segments_per_curve),
        });
    }
    let bound = (uniform * 4.0 + 8.0).ceil();
    if bound > f64::from(limits.max_segments_per_curve) {
        return Err(LineError::LimitExceeded {
            resource: "curve segments",
            required: bound as u64,
            limit: u64::from(limits.max_segments_per_curve),
        });
    }
    Ok(bound as u32)
}
