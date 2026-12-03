//! Built-in fixed, linear, multiple, index and automatic minor locators.
use super::{
    AxisError, AxisRange, TickBudget,
    interval::nonsingular,
    locator::{EdgeInteger, floor_div_mod},
};

/// Borrowed declarations for standard locators that do not own a renderer.
#[derive(Clone, Copy, Debug)]
pub enum BasicLocator<'a> {
    /// No tick locations.
    Null,
    /// Fixed positions; an optional bin count selects the phase nearest zero.
    Fixed {
        /// Explicit positions in their declared order.
        locations: &'a [f64],
        /// Resolved bin count; constructor defaults are applied by the declaration owner.
        bins: Option<usize>,
    },
    /// Equidistant ticks after nonsingular expansion.
    Linear {
        /// Number of points (the standard default is eleven).
        count: usize,
        /// Optional exact-range lookup table.
        presets: &'a [(AxisRange, &'a [f64])],
    },
    /// Integer multiples of a positive base plus a constant offset.
    Multiple {
        /// Positive interval.
        base: f64,
        /// Additive offset.
        offset: f64,
    },
    /// Arithmetic sequence over the data interval (not the view interval).
    Index {
        /// Nonzero interval, allowing directed sequences.
        base: f64,
        /// Additive offset at the first data endpoint.
        offset: f64,
    },
    /// Automatic minor ticks computed from sorted unique major locations.
    AutoMinor {
        /// Resolved rc subdivision count; None denotes the `auto` rule.
        divisions: Option<usize>,
        /// Major tick positions.
        major: &'a [f64],
        /// Log axes intentionally produce no minor ticks for this locator.
        logarithmic: bool,
    },
}

impl BasicLocator<'_> {
    /// Locator-specific autolimit expansion with the explicit rc rounding mode.
    pub fn view_limits(self, view: AxisRange, round_numbers: bool) -> Result<AxisRange, AxisError> {
        self.view_limits_raw([view.min(), view.max()], round_numbers)
    }

    /// Apply the locator view policy before requiring finite endpoints.
    pub fn view_limits_raw(
        self,
        limits: [f64; 2],
        round_numbers: bool,
    ) -> Result<AxisRange, AxisError> {
        let [mut low, mut high] = limits;
        if high < low {
            std::mem::swap(&mut low, &mut high);
        }

        match self {
            Self::Linear { count, .. } => {
                if low == high {
                    low -= 1.;
                    high += 1.;
                }
                if round_numbers {
                    let steps = count.saturating_sub(1).max(1) as f64;
                    let divisor = steps.log10();
                    let (mut exponent, remainder) = floor_div_mod((high - low).log10(), divisor)?;
                    if remainder < 0.5 {
                        exponent -= 1.;
                    }
                    let scale = steps.powf(-exponent);
                    if !scale.is_finite() || scale == 0. {
                        return Err(AxisError::NumericLimit {
                            operation: "linear view limits",
                        });
                    }
                    low = (scale * low).floor() / scale;
                    high = (scale * high).ceil() / scale;
                }
            }
            Self::Multiple { base, offset } if round_numbers => {
                let edge = EdgeInteger::new(base, 0.)?;
                // MultipleLocator applies its directed endpoints before the
                // final nonsingular operation sorts them.
                low = edge.le(limits[0] - offset)? * base + offset;
                high = edge.ge(limits[1] - offset)? * base + offset;
                if low == high {
                    low -= 1.;
                    high += 1.;
                }
            }
            _ => {}
        }
        let (low, high) = nonsingular(low, high, 0.001, 1e-15)?;
        AxisRange::new(low, high)
    }

    /// Evaluate locations using explicit data/view context and optional budget.
    pub fn tick_values(
        self,
        view: AxisRange,
        data: AxisRange,
        budget: TickBudget,
    ) -> Result<Vec<f64>, AxisError> {
        match self {
            Self::Null => Ok(Vec::new()),
            Self::Fixed { locations, bins } => {
                Ok(fixed_indices_by(locations, bins, budget, |v| v.abs())?
                    .into_iter()
                    .map(|i| locations[i])
                    .collect())
            }
            Self::Linear { count, presets } => {
                let (low, high) = view.sorted();
                let (low, high) = nonsingular(low, high, 0.05, 1e-15)?;
                if let Some((_, values)) = presets
                    .iter()
                    .find(|(range, _)| range.min() == low && range.max() == high)
                {
                    finite(values)?;
                    let mut result = budget.reserve(values.len() as u128, "linear preset")?;
                    result.extend_from_slice(values);
                    return Ok(result);
                }
                let mut result = budget.reserve(count as u128, "linear ticks")?;
                if count == 0 {
                    return Ok(result);
                }
                if count == 1 {
                    result.push(low);
                    return Ok(result);
                }
                let delta = high - low;
                let step = delta / (count - 1) as f64;
                for index in 0..count {
                    result.push(if step == 0.0 {
                        index as f64 / (count - 1) as f64 * delta + low
                    } else {
                        index as f64 * step + low
                    });
                }
                result[count - 1] = high;
                finite(&result)?;
                Ok(result)
            }
            Self::Multiple { base, offset } => {
                let edge = EdgeInteger::new(base, 0.)?;
                finite(&[offset])?;
                let (low, high) = view.sorted();
                let low = edge.ge(low - offset)? * base;
                let n = floor_div_mod(high - offset - low + 0.001 * base, base)?.0;
                let count = TickBudget::count((n + 3.).max(0.), "multiple ticks")?;
                let mut result = budget.reserve(count, "multiple ticks")?;
                for index in 0..count {
                    result.push(low - base + index as f64 * base + offset);
                }
                finite(&result)?;
                Ok(result)
            }
            Self::Index { base, offset } => {
                arange(data.min() + offset, data.max() + 1e-12, base, budget)
            }
            Self::AutoMinor {
                divisions,
                major,
                logarithmic,
            } => {
                if logarithmic {
                    return Ok(Vec::new());
                }
                finite(major)?;
                let mut unique = budget.reserve(major.len() as u128, "minor major locations")?;
                unique.extend_from_slice(major);
                unique.sort_unstable_by(f64::total_cmp);
                unique.dedup();
                if unique.len() < 2 {
                    return Ok(Vec::new());
                }
                let majorstep = unique[1] - unique[0];
                let divisions = divisions.unwrap_or_else(|| {
                    let mantissa = 10_f64.powf(majorstep.log10().rem_euclid(1.));
                    if [1., 2.5, 5., 10.]
                        .iter()
                        .any(|&v| (mantissa - v).abs() <= 1e-8 + 1e-5 * v)
                    {
                        5
                    } else {
                        4
                    }
                });
                if divisions == 0 {
                    return Err(AxisError::InvalidParameter {
                        name: "minor divisions",
                    });
                }
                let step = majorstep / divisions as f64;
                if !step.is_finite() || step <= 0. {
                    return Err(AxisError::NumericLimit {
                        operation: "minor step",
                    });
                }
                let (low, high) = view.sorted();
                let origin = unique[0];
                let first = ((low - origin) / step).round_ties_even();
                let stop = ((high - origin) / step).round_ties_even() + 1.;
                let mut result = arange(first, stop, 1., budget)?;
                for value in &mut result {
                    *value = *value * step + origin;
                }
                finite(&result)?;
                Ok(result)
            }
        }
    }
}

/// Select fixed integer locations without converting magnitude comparisons to f64.
pub fn fixed_integer_selection(
    locations: &[i128],
    bins: Option<usize>,
    budget: TickBudget,
    signed_bits: Option<u32>,
) -> Result<(usize, usize), AxisError> {
    let minimum = signed_bits.and_then(|bits| {
        (1..=128).contains(&bits).then(|| {
            if bits == 128 {
                i128::MIN
            } else {
                -(1_i128 << (bits - 1))
            }
        })
    });
    fixed_selection_by(locations, bins, budget, |&v| {
        if Some(v) == minimum {
            v
        } else {
            v.saturating_abs()
        }
    })
}
/// Phase and stride for a fixed floating-point declaration.
pub fn fixed_selection(
    locations: &[f64],
    bins: Option<usize>,
    budget: TickBudget,
) -> Result<(usize, usize), AxisError> {
    fixed_selection_by(locations, bins, budget, |v| v.abs())
}
fn fixed_indices_by<T, M: PartialOrd>(
    locations: &[T],
    bins: Option<usize>,
    budget: TickBudget,
    magnitude: impl Fn(&T) -> M,
) -> Result<Vec<usize>, AxisError> {
    let (phase, step) = fixed_selection_by(locations, bins, budget, magnitude)?;
    let mut indices = budget.reserve(locations.len().div_ceil(step) as u128, "fixed ticks")?;
    indices.extend((phase..locations.len()).step_by(step));
    Ok(indices)
}
pub(super) fn fixed_selection_by<T, M: PartialOrd>(
    locations: &[T],
    bins: Option<usize>,
    budget: TickBudget,
    magnitude: impl Fn(&T) -> M,
) -> Result<(usize, usize), AxisError> {
    let step = match bins {
        Some(0) => {
            return Err(AxisError::InvalidParameter {
                name: "fixed locator bins",
            });
        }
        Some(b) => locations.len().div_ceil(b).max(1),
        None => 1,
    };
    let mut phase = 0;
    if bins.is_some() {
        let mut best = None;
        for candidate in 0..step {
            let mut minimum = None;
            let mut unordered = false;
            for value in locations.iter().skip(candidate).step_by(step) {
                let current = magnitude(value);
                if current.partial_cmp(&current).is_none() {
                    unordered = true;
                    break;
                }
                if minimum.as_ref().is_none_or(|min| current < *min) {
                    minimum = Some(current);
                }
            }
            if candidate == 0 {
                best = if unordered { None } else { minimum };
            } else if !unordered
                && let (Some(current), Some(previous)) = (&minimum, &best)
                && current < previous
            {
                best = minimum;
                phase = candidate;
            }
        }
    }
    budget.check::<usize>(locations.len().div_ceil(step) as u128, "fixed ticks")?;
    Ok((phase, step))
}

fn arange(start: f64, stop: f64, step: f64, budget: TickBudget) -> Result<Vec<f64>, AxisError> {
    finite(&[start, stop, step])?;
    if step == 0. {
        return Err(AxisError::InvalidParameter {
            name: "locator step",
        });
    }
    let count = TickBudget::count(((stop - start) / step).ceil().max(0.), "locator sequence")?;
    let mut result = budget.reserve(count, "locator sequence")?;
    let actual_step = (start + step) - start;
    for index in 0..count {
        result.push(start + index as f64 * actual_step);
    }
    finite(&result)?;
    Ok(result)
}

fn finite(values: &[f64]) -> Result<(), AxisError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(AxisError::NumericLimit {
            operation: "locator values",
        })
    }
}

#[cfg(test)]
mod tests;
