//! Probability-domain locator, independent of the installed axis scale.
use super::{AxisError, AxisRange, MaxNLocator, TickBudget};

/// Logit tick policy with a resolved bin count.
#[derive(Debug, Clone, Copy)]
pub struct LogitLocator {
    /// Select the complementary minor tick sequence.
    pub minor: bool,
    /// Explicit bins, or the caller-resolved automatic tick capacity (at least two).
    pub bins: usize,
    /// Axis minimum-positive declaration; absent/nonfinite uses the upstream default.
    pub minimum_positive: Option<f64>,
}

/// Domain expansion and its observable warning request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogitInterval {
    /// Finite expanded view; rounding may reach a domain endpoint before scale limiting.
    pub view: AxisRange,
    /// The input contained no value between zero and one.
    pub warn_no_probability_data: bool,
}

impl LogitLocator {
    /// Expand singular/boundary intervals, preserving the standard warning boundary.
    pub fn nonsingular(self, lo: f64, hi: f64) -> Result<LogitInterval, AxisError> {
        let (mut lo, mut hi) = if hi < lo { (hi, lo) } else { (lo, hi) };
        let warning = lo.is_finite() && hi.is_finite() && (hi <= 0.0 || lo >= 1.0);
        if !lo.is_finite() || !hi.is_finite() || warning {
            lo = 1e-7;
            hi = 1.0 - 1e-7;
        } else {
            let minpos = self
                .minimum_positive
                .filter(|v| v.is_finite())
                .unwrap_or(1e-7);
            if lo <= 0.0 {
                lo = minpos;
            }
            if hi >= 1.0 {
                hi = 1.0 - minpos;
            }
            if lo == hi {
                lo *= 0.1;
                hi = 1.0 - lo;
            }
        }
        Ok(LogitInterval {
            view: AxisRange::new(lo, hi)?,
            warn_no_probability_data: warning,
        })
    }

    /// Select ideal probability ticks or the standard zoomed linear fallback.
    pub fn tick_values(self, view: AxisRange, budget: TickBudget) -> Result<Vec<f64>, AxisError> {
        if self.bins == 0 {
            return Err(AxisError::InvalidParameter { name: "logit bins" });
        }
        let view = self.nonsingular(view.min(), view.max())?.view;
        let (lo, hi) = (view.min(), view.max());
        // Axis setters apply their scale limiter after nonsingular expansion.
        // Only tick generation requires the expanded interval to remain open.
        if lo <= 0.0 || hi >= 1.0 || hi <= 0.0 || lo >= 1.0 {
            return Err(AxisError::InvalidParameter {
                name: "logit minimum positive",
            });
        }

        let lower = if lo < 0.5 {
            lo.log10().floor()
        } else if lo < 0.9 {
            0.0
        } else {
            -(1.0 - lo).log10().ceil()
        } as i32;
        let upper = if hi <= 0.5 {
            hi.log10().ceil()
        } else if hi <= 0.9 {
            1.0
        } else {
            -(1.0 - hi).log10().floor()
        } as i32;
        let ideal = upper - lower - 1;
        if ideal < 2 {
            if self.minor {
                return Ok(Vec::new());
            }
            let mut linear = MaxNLocator::with_steps(self.bins, &[1.0, 2.0, 5.0, 10.0])?;
            linear.set_budget(budget);
            return linear.tick_values(view);
        }
        let stride = (ideal as usize).div_ceil(self.bins).max(1) as i32;
        let count = if stride > 1 {
            (lower..=upper)
                .filter(|b| (b.rem_euclid(stride) != 0) == self.minor)
                .count()
        } else if self.minor {
            (lower..upper)
                .map(|b| if b == -1 || b == 0 { 3 } else { 8 })
                .sum()
        } else {
            (upper - lower + 1) as usize
        };
        let mut ticks = budget.reserve::<f64>(count as u128, "logit ticks")?;
        if stride > 1 || !self.minor {
            for b in lower..=upper {
                if stride == 1 || (b.rem_euclid(stride) != 0) == self.minor {
                    ticks.push(if b < 0 {
                        10_f64.powf(f64::from(b))
                    } else if b > 0 {
                        1.0 - 10_f64.powf(f64::from(-b))
                    } else {
                        0.5
                    });
                }
            }
        } else {
            for b in lower..upper {
                if b < -1 {
                    ticks.extend((2..10).map(|n| f64::from(n) * 10_f64.powf(f64::from(b))));
                } else if b == -1 {
                    ticks.extend((2..5).map(|n| f64::from(n) / 10.0));
                } else if b == 0 {
                    ticks.extend((6..9).map(|n| f64::from(n) / 10.0));
                } else {
                    ticks.extend(
                        (2..10)
                            .rev()
                            .map(|n| 1.0 - f64::from(n) * 10_f64.powf(f64::from(-b - 1))),
                    );
                }
            }
        }
        Ok(ticks)
    }
}

#[cfg(test)]
#[path = "logit/tests.rs"]
mod tests;
