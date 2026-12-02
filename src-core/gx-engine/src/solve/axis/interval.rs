//! Shared finite interval expansion for locators and autoscale.

use super::AxisError;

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
