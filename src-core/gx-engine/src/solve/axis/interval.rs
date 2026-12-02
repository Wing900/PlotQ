//! Shared finite interval expansion for locators and autoscale.

use super::AxisError;

/// Shared LogLocator range expansion; the boolean requests a no-positive-data warning.
pub(crate) fn log_nonsingular(
    low: f64,
    high: f64,
    base: f64,
    minimum_positive: Option<f64>,
) -> Result<(f64, f64, bool), AxisError> {
    if !base.is_finite() || base <= 0.0 || base == 1.0 {
        return Err(AxisError::InvalidParameter { name: "log base" });
    }
    if !low.is_finite() || !high.is_finite() {
        return Ok((1.0, 10.0, false));
    }
    let (mut low, mut high) = (low.min(high), low.max(high));
    if high <= 0.0 {
        return Ok((1.0, 10.0, true));
    }
    if low <= 0.0 {
        low = minimum_positive
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1e-300);
    }
    if low == high {
        let exponent = low.ln() / base.ln();
        let below = base.powf(exponent.floor());
        let above = base.powf(exponent.ceil());
        low = if below == low { below / base } else { below };
        high = if above == high { above * base } else { above };
    }
    if !low.is_finite() || !high.is_finite() || low <= 0.0 || high <= 0.0 {
        return Err(AxisError::NumericLimit {
            operation: "log nonsingular range",
        });
    }
    Ok((low, high, false))
}

/// Shared LogLocator view-limit stage; retains locator output order.
pub(crate) fn log_view_limits(
    view: super::AxisRange,
    base: f64,
    minimum_positive: Option<f64>,
    round_numbers: bool,
) -> Result<super::AxisRange, AxisError> {
    let (mut low, mut high, _) = log_nonsingular(view.min(), view.max(), base, minimum_positive)?;
    if round_numbers {
        low = base.powf((low.ln() / base.ln()).floor());
        high = base.powf((high.ln() / base.ln()).ceil());
    }
    super::AxisRange::new(low, high)
}

pub(crate) fn nonsingular(
    vmin: f64,
    vmax: f64,
    expander: f64,
    tiny: f64,
) -> Result<(f64, f64), AxisError> {
    if !vmin.is_finite() || !vmax.is_finite() {
        return Ok((-expander, expander));
    }
    let (mut low, mut high) = if vmax < vmin {
        (vmax, vmin)
    } else {
        (vmin, vmax)
    };
    let max_abs = low.abs().max(high.abs());
    if max_abs < (1e6 / tiny) * f64::MIN_POSITIVE {
        return Ok((-expander, expander));
    }
    if high - low <= max_abs * tiny {
        if low == 0.0 && high == 0.0 {
            return Ok((-expander, expander));
        }
        low -= expander * low.abs();
        high += expander * high.abs();
    }
    if !low.is_finite() || !high.is_finite() || low >= high {
        return Err(AxisError::NumericLimit {
            operation: "degenerate range expansion",
        });
    }
    Ok((low, high))
}
