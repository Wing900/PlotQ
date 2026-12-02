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
        low = decade_boundary(low, base, false, false);
        high = decade_boundary(high, base, true, false);
    }
    if !low.is_finite() || !high.is_finite() || low <= 0.0 || high <= 0.0 {
        return Err(AxisError::NumericLimit {
            operation: "log nonsingular range",
        });
    }
    Ok((low, high, false))
}

/// Signed base-power boundary shared by logarithmic locator policies.
pub(crate) fn decade_boundary(value: f64, base: f64, upper: bool, inclusive: bool) -> f64 {
    if value == 0. {
        return value;
    }
    if value < 0. {
        return -decade_boundary(-value, base, !upper, inclusive);
    }
    let exponent = value.ln() / base.ln();
    let mut boundary = base.powf(if upper {
        exponent.ceil()
    } else {
        exponent.floor()
    });
    if !inclusive && boundary == value {
        boundary = if upper {
            boundary * base
        } else {
            boundary / base
        };
    }
    boundary
}

/// Shared LogLocator view-limit stage; retains locator output order.
pub(crate) fn log_view_limits(
    view: super::AxisRange,
    base: f64,
    minimum_positive: Option<f64>,
    round_numbers: bool,
) -> Result<super::AxisRange, AxisError> {
    log_view_limits_raw(
        [view.min(), view.max()],
        base,
        minimum_positive,
        round_numbers,
    )
}

pub(crate) fn log_view_limits_raw(
    limits: [f64; 2],
    base: f64,
    minimum_positive: Option<f64>,
    round_numbers: bool,
) -> Result<super::AxisRange, AxisError> {
    let (mut low, mut high, _) = log_nonsingular(limits[0], limits[1], base, minimum_positive)?;

    if round_numbers {
        low = decade_boundary(low, base, false, true);
        high = decade_boundary(high, base, true, true);
    }
    super::AxisRange::new(low, high)
}

/// Expand a raw interval using the shared Matplotlib nonsingular policy.
pub fn nonsingular(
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
