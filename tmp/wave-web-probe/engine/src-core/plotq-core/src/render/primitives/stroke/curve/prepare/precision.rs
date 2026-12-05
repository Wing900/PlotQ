//! f64 anchor/f32 local encoding and screen-error checks.
use super::{LineError, LinePrecision, LineView};

pub(super) fn encode_point(
    point: [f64; 2],
    anchor: [f64; 2],
    scale: [f64; 2],
    budget_px: f64,
    max_abs_local: &mut [f64; 2],
) -> Result<[f32; 2], LineError> {
    let local = [point[0] - anchor[0], point[1] - anchor[1]];
    if !local.iter().all(|value| value.is_finite()) {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: f64::INFINITY,
            budget_px,
        });
    }
    for axis in 0..2 {
        max_abs_local[axis] = max_abs_local[axis].max(local[axis].abs());
    }
    let encoded = [local[0] as f32, local[1] as f32];
    if !encoded.iter().all(|value| value.is_finite()) {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: f64::INFINITY,
            budget_px,
        });
    }
    for axis in 0..2 {
        let error_px = (f64::from(encoded[axis]) - local[axis]).abs() * scale[axis].abs();
        if !error_px.is_finite() || error_px > budget_px {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px,
                budget_px,
            });
        }
    }
    Ok(encoded)
}

pub(super) fn estimate_precision(
    max_abs_local: [f64; 2],
    anchor: [f64; 2],
    view: &LineView,
    budget_px: f64,
) -> Result<LinePrecision, LineError> {
    if !budget_px.is_finite() || budget_px <= 0.0 {
        return Err(LineError::InvalidConfiguration {
            name: "curve precision budget",
        });
    }
    if max_abs_local == [0.0, 0.0] {
        return Ok(LinePrecision {
            local_span_px: [0.0, 0.0],
            anchor_offset_px: [0.0, 0.0],
            estimated_error_px: 0.0,
            budget_px,
        });
    }
    let scale = view.scale();
    if !scale.iter().all(|value| value.is_finite()) {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: f64::INFINITY,
            budget_px,
        });
    }
    let anchor_offset = view.anchor_offset(anchor);
    let mut local_span_px = [0.0; 2];
    let mut anchor_offset_px = [0.0; 2];
    for axis in 0..2 {
        local_span_px[axis] = (max_abs_local[axis] * scale[axis]).abs();
        anchor_offset_px[axis] = (anchor_offset[axis] * scale[axis]).abs();
        if !local_span_px[axis].is_finite() || !anchor_offset_px[axis].is_finite() {
            return Err(LineError::PrecisionBudgetExceeded {
                error_px: f64::INFINITY,
                budget_px,
            });
        }
    }
    let relative = f64::from(f32::EPSILON);
    let estimated_error_px =
        (local_span_px[0] + local_span_px[1] + anchor_offset_px[0] + anchor_offset_px[1])
            * relative;
    if estimated_error_px > budget_px {
        return Err(LineError::PrecisionBudgetExceeded {
            error_px: estimated_error_px,
            budget_px,
        });
    }
    Ok(LinePrecision {
        local_span_px,
        anchor_offset_px,
        estimated_error_px,
        budget_px,
    })
}
