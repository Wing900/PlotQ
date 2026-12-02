mod view_limits;

use super::interval::nonsingular;

use super::{AxisError, AxisRange, TickBudget, power_of_ten};

/// Upstream warning threshold, retained for caller diagnostics.
/// This value imposes no native limit; use [`TickBudget`] for explicit policy.
pub const MAX_TICKS: usize = 1000;

const DEFAULT_STEPS: [f64; 10] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0];
const AUTO_STEPS: [f64; 5] = [1.0, 2.0, 2.5, 5.0, 10.0];

/// Which ticks exactly on a view edge should be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Prune {
    /// Keep every generated location.
    #[default]
    None,
    /// Remove the first location.
    Lower,
    /// Remove the last location.
    Upper,
    /// Remove both the first and last locations.
    Both,
}

/// Matplotlib-style linear locator with a maximum bin count.
///
/// The default steps, extension staircase, edge tolerance and integer/symmetric
/// handling follow Matplotlib 3.11.2 `MaxNLocator`. The default methods use data limits; explicit rounding methods also
/// support `axes.autolimit_mode == "round_numbers"`.
#[derive(Debug, Clone)]
pub struct MaxNLocator {
    nbins: usize,
    budget: TickBudget,
    extended_steps: Vec<f64>,
    integer: bool,
    symmetric: bool,
    legacy_3d: bool,
    prune: Prune,
    min_n_ticks: usize,
}

impl MaxNLocator {
    /// Create a locator with the Matplotlib default step sequence.
    ///
    /// `nbins` must be positive. Resource policy is configured independently.
    pub fn new(nbins: usize) -> Result<Self, AxisError> {
        validate_nbins(nbins)?;
        Ok(Self::with_defaults(nbins))
    }

    /// Create a locator with a custom ascending step sequence.
    ///
    /// Steps must be finite, strictly increasing, start at or above 1 and end
    /// at or below 10. As in Matplotlib, 1 and 10 are prepended/appended when
    /// omitted.
    pub fn with_steps(nbins: usize, steps: &[f64]) -> Result<Self, AxisError> {
        validate_nbins(nbins)?;
        let steps = validate_steps(steps)?;
        let extended_steps = extend_steps(&steps);
        Ok(Self {
            nbins,
            budget: TickBudget::default(),
            extended_steps,
            integer: false,
            symmetric: false,
            legacy_3d: false,
            prune: Prune::None,
            min_n_ticks: 2,
        })
    }

    fn with_defaults(nbins: usize) -> Self {
        let steps = DEFAULT_STEPS.to_vec();
        let extended_steps = extend_steps(&steps);
        Self {
            nbins,
            budget: TickBudget::default(),
            extended_steps,
            integer: false,
            symmetric: false,
            legacy_3d: false,
            prune: Prune::None,
            min_n_ticks: 2,
        }
    }

    fn with_auto_steps(nbins: usize) -> Self {
        let steps = AUTO_STEPS.to_vec();
        let extended_steps = extend_steps(&steps);
        Self {
            nbins,
            budget: TickBudget::default(),
            extended_steps,
            integer: false,
            symmetric: false,
            legacy_3d: false,
            prune: Prune::None,
            min_n_ticks: 2,
        }
    }

    /// Set an explicit output/workspace budget; default construction has no ceiling.
    pub fn set_budget(&mut self, budget: TickBudget) {
        self.budget = budget;
    }

    /// Replace the accepted step sequence, leaving the old sequence intact on
    /// validation failure.
    pub fn set_steps(&mut self, steps: &[f64]) -> Result<(), AxisError> {
        let steps = validate_steps(steps)?;
        self.extended_steps = extend_steps(&steps);
        Ok(())
    }

    /// Enable integer-only tick generation when enough integer points exist.
    pub fn set_integer(&mut self, integer: bool) {
        self.integer = integer;
    }

    /// Make the effective range symmetric around zero.
    pub fn set_symmetric(&mut self, symmetric: bool) {
        self.symmetric = symmetric;
    }

    /// Preserve the standard 3D raw-step adjustment (multiply by 23, divide by 24).
    pub fn set_legacy_3d(&mut self, enabled: bool) {
        self.legacy_3d = enabled;
    }

    /// Generate the unpruned locations from a previously prepared interval.
    pub fn raw_tick_values(
        &self,
        view: AxisRange,
        round_numbers: bool,
    ) -> Result<Vec<f64>, AxisError> {
        // Public source `_raw_ticks` evaluates the sum before division. Keep
        // that IEEE boundary even though the internal range solver uses a
        // compensated mean to avoid intermediate overflow.
        if !(view.min() + view.max()).is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "direct locator arange",
            });
        }
        self.raw_ticks(view.min(), view.max(), self.nbins, round_numbers)
    }

    /// Select which edge locations to remove.
    pub fn set_prune(&mut self, prune: Prune) {
        self.prune = prune;
    }

    /// Set the minimum number of visible locations.
    ///
    /// Zero is clamped to one, matching Matplotlib's `max(1, min_n_ticks)`.
    pub fn set_min_n_ticks(&mut self, min_n_ticks: usize) {
        self.min_n_ticks = min_n_ticks.max(1);
    }

    /// Compute ascending data-space tick locations for `view`.
    ///
    /// Reversed views are sorted internally. Degenerate views are expanded
    /// using Matplotlib's `MaxNLocator` `_nonsingular` parameters. Returned
    /// locations may include edge ticks just outside the view.
    pub fn tick_values(&self, view: AxisRange) -> Result<Vec<f64>, AxisError> {
        self.tick_values_with_rounding(view, false)
    }

    fn raw_ticks(
        &self,
        vmin: f64,
        vmax: f64,
        nbins: usize,
        round_numbers: bool,
    ) -> Result<Vec<f64>, AxisError> {
        let (scale, offset) = scale_range(vmin, vmax, nbins)?;
        let shifted_vmin = vmin - offset;
        let shifted_vmax = vmax - offset;

        let mut steps = Vec::with_capacity(self.extended_steps.len());
        for &base in &self.extended_steps {
            let step = base * scale;
            if !step.is_finite() || step <= 0.0 {
                return Err(AxisError::NumericLimit {
                    operation: "scaled tick step",
                });
            }
            steps.push(step);
        }

        if self.integer {
            steps.retain(|step| *step < 1.0 || (*step - step.round()).abs() < 0.001);
            if steps.is_empty() {
                return Err(AxisError::NumericLimit {
                    operation: "integer tick step",
                });
            }
        }

        let mut raw_step = (shifted_vmax - shifted_vmin) / nbins as f64;
        if self.legacy_3d {
            raw_step = raw_step * 23.0 / 24.0;
        }
        if !raw_step.is_finite() || raw_step <= 0.0 {
            return Err(AxisError::NumericLimit {
                operation: "raw tick step",
            });
        }

        let mut istep = steps.len() - 1;
        for (index, &step) in steps.iter().enumerate() {
            if step >= raw_step {
                let spans_view = if round_numbers {
                    let (floor, _) = floor_div_mod(shifted_vmin, step)?;
                    floor * step + step * nbins as f64 >= shifted_vmax
                } else {
                    true
                };
                if spans_view {
                    istep = index;
                    break;
                }
            }
        }

        let mut last_ticks = Vec::new();
        for &candidate in steps[..=istep].iter().rev() {
            let mut step = candidate;
            if self.integer
                && shifted_vmax.floor() - shifted_vmin.ceil() >= self.min_n_ticks as f64 - 1.0
            {
                step = step.max(1.0);
            }

            let (best_quotient, _) = floor_div_mod(shifted_vmin, step)?;
            let best_vmin = best_quotient * step;
            if !best_vmin.is_finite() {
                return Err(AxisError::NumericLimit {
                    operation: "tick origin",
                });
            }

            let edge = EdgeInteger::new(step, offset)?;
            let low = edge.le(shifted_vmin - best_vmin)?;
            let high = edge.ge(shifted_vmax - best_vmin)?;
            let (ticks, visible) = build_ticks(
                low,
                high,
                step,
                best_vmin,
                offset,
                (shifted_vmin, shifted_vmax),
                self.budget,
            )?;
            last_ticks = ticks;
            if visible >= self.min_n_ticks {
                break;
            }
        }

        if last_ticks.is_empty() {
            return Err(AxisError::NumericLimit {
                operation: "empty tick set",
            });
        }
        Ok(last_ticks)
    }
}

/// Auto locator using Matplotlib's non-classic step sequence.
///
/// Matplotlib obtains an auto bin count from `Axis.get_tick_space()`, which
/// depends on axis length and font metrics. GX deliberately accepts the target
/// tick capacity from the caller. It is clamped to `1..=9` here, matching the
/// official `nbins='auto'` clamp for the default `min_n_ticks=2`.
#[derive(Debug, Clone)]
pub struct AutoLocator {
    locator: MaxNLocator,
    tick_space: usize,
}

impl AutoLocator {
    /// Create an auto locator with the default tick capacity of 9.
    pub fn new() -> Self {
        Self::with_tick_space(9)
    }

    /// Create an auto locator with a caller-provided tick capacity.
    ///
    /// The value is the maximum number of ticks expected to fit, not a pixel
    /// length. It is clamped to `1..=9`; zero therefore behaves like one.
    pub fn with_tick_space(tick_space: usize) -> Self {
        let clamped = tick_space.clamp(1, 9);
        Self {
            locator: MaxNLocator::with_auto_steps(clamped),
            tick_space,
        }
    }

    /// Replace the caller-provided tick capacity, clamped as in construction.
    pub fn set_tick_space(&mut self, tick_space: usize) {
        self.tick_space = tick_space;
        self.locator.nbins = tick_space.clamp(1, 9);
    }

    /// Configure the shared locator resource policy, preserved across capacity changes.
    pub fn set_budget(&mut self, budget: TickBudget) {
        self.locator.set_budget(budget);
    }

    /// Return the unclamped capacity supplied by the caller.
    pub fn tick_space(&self) -> usize {
        self.tick_space
    }

    /// Compute ascending locations using the configured capacity.
    pub fn tick_values(&self, view: AxisRange) -> Result<Vec<f64>, AxisError> {
        self.locator.tick_values(view)
    }
}

impl Default for AutoLocator {
    fn default() -> Self {
        Self::new()
    }
}

fn validate_nbins(nbins: usize) -> Result<(), AxisError> {
    if nbins == 0 {
        return Err(AxisError::InvalidParameter { name: "nbins" });
    }
    Ok(())
}

fn validate_steps(steps: &[f64]) -> Result<Vec<f64>, AxisError> {
    if steps.is_empty()
        || steps.iter().any(|step| !step.is_finite())
        || steps.windows(2).any(|pair| pair[1] <= pair[0])
        || steps[0] < 1.0
        || steps[steps.len() - 1] > 10.0
    {
        return Err(AxisError::InvalidParameter { name: "steps" });
    }
    let mut normalized = steps.to_vec();
    if normalized[0] != 1.0 {
        normalized.insert(0, 1.0);
    }
    if normalized[normalized.len() - 1] != 10.0 {
        normalized.push(10.0);
    }
    Ok(normalized)
}

fn extend_steps(steps: &[f64]) -> Vec<f64> {
    let mut extended = Vec::with_capacity(steps.len() * 2 + 1);
    for &step in &steps[..steps.len() - 1] {
        extended.push(0.1 * step);
    }
    extended.extend_from_slice(steps);
    extended.push(10.0 * steps[1]);
    extended
}

fn scale_range(vmin: f64, vmax: f64, nbins: usize) -> Result<(f64, f64), AxisError> {
    let span = (vmax - vmin).abs();
    if !span.is_finite() || span <= 0.0 || nbins == 0 {
        return Err(AxisError::NumericLimit {
            operation: "range scale",
        });
    }
    let mean = vmin / 2.0 + vmax / 2.0;
    let offset = if mean.abs() / span < 100.0 {
        0.0
    } else {
        let exponent = mean.abs().log10().floor();
        if !exponent.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "range offset",
            });
        }
        let magnitude = power_of_ten(exponent as i32)?;
        if mean.is_sign_negative() {
            -magnitude
        } else {
            magnitude
        }
    };
    let scaled_span = span / nbins as f64;
    if !scaled_span.is_finite() || scaled_span <= 0.0 {
        return Err(AxisError::NumericLimit {
            operation: "range scale",
        });
    }
    let exponent = scaled_span.log10().floor();
    if !exponent.is_finite() {
        return Err(AxisError::NumericLimit {
            operation: "range scale",
        });
    }
    Ok((power_of_ten(exponent as i32)?, offset))
}

pub(super) struct EdgeInteger {
    step: f64,
    offset_abs: f64,
}

impl EdgeInteger {
    pub(super) fn new(step: f64, offset: f64) -> Result<Self, AxisError> {
        if !step.is_finite() || step <= 0.0 || !offset.is_finite() {
            return Err(AxisError::InvalidParameter { name: "edge step" });
        }
        Ok(Self {
            step,
            offset_abs: offset.abs(),
        })
    }

    fn tolerance(&self) -> f64 {
        if self.offset_abs > 0.0 {
            let digits = (self.offset_abs / self.step).log10();
            let raw = if digits.is_finite() {
                10.0_f64.powf(digits - 12.0)
            } else if digits.is_sign_negative() {
                0.0
            } else {
                f64::INFINITY
            };
            raw.clamp(1e-10, 0.4999)
        } else {
            1e-10
        }
    }

    pub(super) fn le(&self, x: f64) -> Result<f64, AxisError> {
        let (floor, remainder) = floor_div_mod(x, self.step)?;
        if ((remainder / self.step) - 1.0).abs() < self.tolerance() {
            Ok(floor + 1.0)
        } else {
            Ok(floor)
        }
    }

    pub(super) fn ge(&self, x: f64) -> Result<f64, AxisError> {
        let (floor, remainder) = floor_div_mod(x, self.step)?;
        if (remainder / self.step).abs() < self.tolerance() {
            Ok(floor)
        } else {
            Ok(floor + 1.0)
        }
    }
}

/// Python-compatible float floor division and remainder for a positive divisor.
///
/// Matplotlib uses `x // step` and `divmod(x, step)`. Computing
/// `(x / step).floor()` differs by one whenever the quotient rounds across an
/// integer. This follows CPython's `_float_div_mod`: fmod, sign correction,
/// then floor adjustment.
pub(super) fn floor_div_mod(x: f64, divisor: f64) -> Result<(f64, f64), AxisError> {
    if !x.is_finite() || !divisor.is_finite() || divisor <= 0.0 {
        return Err(AxisError::NumericLimit {
            operation: "floor division",
        });
    }
    let mut remainder = x % divisor;
    let mut division = (x - remainder) / divisor;
    if remainder != 0.0 && remainder.is_sign_negative() {
        remainder += divisor;
        division -= 1.0;
    }
    if remainder == 0.0 {
        remainder = 0.0;
    }
    if !division.is_finite() || !remainder.is_finite() {
        return Err(AxisError::NumericLimit {
            operation: "floor division",
        });
    }
    let mut floor = division.floor();
    if division - floor > 0.5 {
        floor += 1.0;
    }
    Ok((floor, remainder))
}

fn build_ticks(
    low: f64,
    high: f64,
    step: f64,
    best_vmin: f64,
    offset: f64,
    shifted_view: (f64, f64),
    budget: TickBudget,
) -> Result<(Vec<f64>, usize), AxisError> {
    let (shifted_vmin, shifted_vmax) = shifted_view;
    let span = high - low;
    if !span.is_finite() || span < 0.0 {
        return Err(AxisError::NumericLimit {
            operation: "tick count",
        });
    }
    let count = (span + 1.0).round();
    if !count.is_finite() || count < 1.0 {
        return Err(AxisError::NumericLimit {
            operation: "tick count",
        });
    }
    let count = TickBudget::count(count, "linear tick count")?;
    let mut ticks = budget.reserve::<f64>(count, "linear ticks")?;
    let mut visible = 0;
    for index in 0..count as usize {
        let raw = (low + index as f64) * step + best_vmin;
        if !raw.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "tick location",
            });
        }
        if raw >= shifted_vmin && raw <= shifted_vmax {
            visible += 1;
        }
        let tick = raw + offset;
        if !tick.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "tick location",
            });
        }
        ticks.push(tick);
    }
    Ok((ticks, visible))
}

fn apply_prune(locations: &mut Vec<f64>, prune: Prune) {
    match prune {
        Prune::None => {}
        Prune::Lower => {
            if !locations.is_empty() {
                locations.remove(0);
            }
        }
        Prune::Upper => {
            locations.pop();
        }
        Prune::Both => {
            if !locations.is_empty() {
                locations.remove(0);
            }
            locations.pop();
        }
    }
}
