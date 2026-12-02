//! Pure symmetric-log and inverse-hyperbolic-sine tick policies.
use super::{AxisError, AxisRange, TickBudget};

/// Signed logarithmic decades separated by an explicit linear threshold.
#[derive(Debug, Clone, Copy)]
pub struct SymmetricalLogLocator<'a> {
    /// Positive logarithm base, other than one.
    pub base: f64,
    /// Positive linear-region boundary.
    pub linear_threshold: f64,
    /// Ordered decade multipliers, retaining duplicates.
    pub subs: &'a [f64],
    /// Target tick count used to choose the decade stride.
    pub numticks: usize,
}

impl SymmetricalLogLocator<'_> {
    /// Apply signed-decade rounding followed by the standard view expansion.
    pub fn view_limits(self, view: AxisRange, round_numbers: bool) -> Result<AxisRange, AxisError> {
        self.view_limits_raw([view.min(), view.max()], round_numbers)
    }

    /// Signed-decade view expansion accepting raw IEEE metadata.
    pub fn view_limits_raw(
        self,
        limits: [f64; 2],
        round_numbers: bool,
    ) -> Result<AxisRange, AxisError> {
        use super::interval::{decade_boundary, nonsingular};
        if !self.base.is_finite() || self.base <= 0. || self.base == 1. {
            return Err(AxisError::InvalidParameter {
                name: "symmetric log base",
            });
        }
        let [mut low, mut high] = limits;
        if high < low {
            std::mem::swap(&mut low, &mut high);
        }
        if round_numbers {
            low = decade_boundary(low, self.base, false, true);
            high = decade_boundary(high, self.base, true, true);
            if low == high {
                low = decade_boundary(low, self.base, false, false);
                high = decade_boundary(high, self.base, true, false);
            }
        }
        let (low, high) = nonsingular(low, high, 0.001, 1e-15)?;
        AxisRange::new(low, high)
    }

    /// Locate ticks from the current view, independently of the installed scale.
    pub fn tick_values(self, view: AxisRange, budget: TickBudget) -> Result<Vec<f64>, AxisError> {
        let t = self.linear_threshold;
        if !self.base.is_finite()
            || self.base <= 0.0
            || self.base == 1.0
            || !t.is_finite()
            || t <= 0.0
            || self.subs.is_empty()
            || self.subs.iter().any(|s| !s.is_finite())
        {
            return Err(AxisError::InvalidParameter {
                name: "symmetric log declaration",
            });
        }
        let (lo, hi) = view.sorted();
        if -t <= lo && lo < hi && hi <= t {
            let mut values = budget.reserve::<f64>(3, "symmetric linear ticks")?;
            values.extend([lo, 0.0, hi]);
            values.sort_by(f64::total_cmp);
            values.dedup_by(|a, b| *a == *b);
            return Ok(values);
        }
        let negative = lo < -t;
        let positive = hi > t;
        let zero = (negative && hi > -t) || (positive && lo < t);
        let log_range = |a: f64, b: f64| {
            (
                (a.ln() / self.base.ln()).floor(),
                (b.ln() / self.base.ln()).ceil(),
            )
        };
        let a = if negative {
            log_range((-t).min(hi).abs(), lo.abs() + 1.0)
        } else {
            (0.0, 0.0)
        };
        let c = if positive {
            log_range(t.max(lo), hi + 1.0)
        } else {
            (0.0, 0.0)
        };
        if self.numticks == 1 && !negative && !positive {
            return Err(AxisError::InvalidParameter {
                name: "symmetric numticks",
            });
        }
        let total = a.1 - a.0 + c.1 - c.0 + f64::from(zero);
        let stride = (total / (self.numticks as f64 - 1.0)).floor().max(1.0);
        let count = |r: (f64, f64)| {
            TickBudget::count(
                if stride.is_infinite() {
                    f64::from(r.1 > r.0)
                } else {
                    ((r.1 - r.0) / stride).ceil().max(0.0)
                },
                "symmetric decades",
            )
        };
        let na = count(a)?;
        let nc = count(c)?;
        let capacity = na
            .checked_add(nc)
            .and_then(|n| n.checked_mul(self.subs.len() as u128))
            .and_then(|n| n.checked_add(u128::from(zero)))
            .ok_or(AxisError::CapacityOverflow {
                operation: "symmetric ticks",
            })?;
        let mut values = budget.reserve::<f64>(capacity, "symmetric ticks")?;
        let mut append = |decade: f64| -> Result<(), AxisError> {
            for &sub in self.subs {
                let value = sub * decade;
                if !value.is_finite() {
                    return Err(AxisError::NumericLimit {
                        operation: "symmetric tick",
                    });
                }
                values.push(value);
            }
            Ok(())
        };
        for i in (0..na as usize).rev() {
            append(
                -self
                    .base
                    .powf(if i == 0 { a.0 } else { a.0 + i as f64 * stride }),
            )?;
        }
        // The zero tick has no multiplier fanout.
        if zero {
            values.push(0.0);
        }
        for i in 0..nc as usize {
            let decade = self
                .base
                .powf(if i == 0 { c.0 } else { c.0 + i as f64 * stride });
            for &sub in self.subs {
                let value = sub * decade;
                if !value.is_finite() {
                    return Err(AxisError::NumericLimit {
                        operation: "symmetric tick",
                    });
                }
                values.push(value);
            }
        }
        Ok(values)
    }
}

/// Uniform screen-space sampling with base-rounded inverse-sinh locations.
#[derive(Debug, Clone, Copy)]
pub struct AsinhLocator<'a> {
    /// Nonzero width of the quasi-linear region (normally positive).
    pub linear_width: f64,
    /// Number of screen-space samples.
    pub numticks: usize,
    /// Fractional near-symmetry threshold used by the axis call.
    pub symmetry_threshold: f64,
    /// Values greater than one round to powers of this base; other values round in decimal.
    pub base: f64,
    /// Optional ordered power multipliers.
    pub subs: &'a [f64],
}

impl AsinhLocator<'_> {
    /// Apply the standard axis-call near-symmetry rule, then locate ticks.
    pub fn axis_ticks(self, view: AxisRange, budget: TickBudget) -> Result<Vec<f64>, AxisError> {
        let (lo, hi) = (view.min(), view.max());
        let view = if lo * hi < 0.0 && (1.0 + hi / lo).abs() < self.symmetry_threshold {
            let bound = lo.abs().max(hi.abs());
            AxisRange::new(-bound, bound)?
        } else {
            view
        };
        self.tick_values(view, budget)
    }

    /// Locate ticks while preserving directed view sampling and standard fallback.
    pub fn tick_values(self, view: AxisRange, budget: TickBudget) -> Result<Vec<f64>, AxisError> {
        let width = self.linear_width;
        if !width.is_finite()
            || width == 0.0
            || !self.base.is_finite()
            || !self.symmetry_threshold.is_finite()
            || self.subs.iter().any(|s| !s.is_finite())
        {
            return Err(AxisError::InvalidParameter {
                name: "asinh declaration",
            });
        }
        let lo = width * (view.min() / width).asinh();
        let hi = width * (view.max() / width).asinh();
        if !lo.is_finite() || !hi.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "asinh view",
            });
        }
        let mut grid = linspace(lo, hi, self.numticks, budget)?;
        if lo * hi < 0.0 {
            if self.numticks == 0 {
                return Err(AxisError::InvalidParameter {
                    name: "asinh zero samples across origin",
                });
            }
            grid.retain(|y| (y / (hi - lo)).abs() > 0.5 / self.numticks as f64);
            budget.check::<f64>(grid.len() as u128 + 1, "asinh zero tick")?;
            grid.try_reserve(1).map_err(|_| AxisError::Allocation {
                operation: "asinh zero tick",
            })?;
            grid.push(0.0);
        }
        let multiplier_count = if self.base > 1.0 {
            self.subs.len().max(1)
        } else {
            1
        };
        let capacity = (grid.len() as u128)
            .checked_mul(multiplier_count as u128)
            .ok_or(AxisError::CapacityOverflow {
                operation: "asinh ticks",
            })?;
        let mut ticks = budget.reserve::<f64>(capacity, "asinh ticks")?;
        for y in grid {
            let x = width * (y / width).sinh();
            if !x.is_finite() {
                return Err(AxisError::NumericLimit {
                    operation: "inverse asinh tick",
                });
            }
            if self.base > 1.0 {
                let power = if x == 0.0 {
                    0.0
                } else {
                    x.signum() * self.base.powf((x.abs().ln() / self.base.ln()).floor())
                };
                if self.subs.is_empty() {
                    ticks.push(power);
                } else {
                    ticks.extend(self.subs.iter().map(|s| s * power));
                }
            } else {
                let power = if y == 0.0 {
                    1.0
                } else {
                    10_f64.powf(x.abs().log10().floor())
                };
                ticks.push(power * (x / power).round_ties_even());
            }
        }
        if ticks.iter().any(|t| !t.is_finite()) {
            return Err(AxisError::NumericLimit {
                operation: "rounded asinh tick",
            });
        }
        ticks.sort_by(f64::total_cmp);
        ticks.dedup_by(|a, b| *a == *b);
        if ticks.len() < 2 {
            linspace(view.min(), view.max(), self.numticks, budget)
        } else {
            Ok(ticks)
        }
    }
}

fn linspace(lo: f64, hi: f64, count: usize, budget: TickBudget) -> Result<Vec<f64>, AxisError> {
    let mut values = budget.reserve::<f64>(count as u128, "asinh samples")?;
    let step = (hi - lo) / (count.saturating_sub(1).max(1) as f64);
    for i in 0..count {
        values.push(if count > 1 && i == count - 1 {
            hi
        } else {
            lo + i as f64 * step
        });
    }
    Ok(values)
}

#[cfg(test)]
#[path = "symmetric/tests.rs"]
mod tests;
