use super::{LogTickBudget, validate_base};
use crate::solve::axis::{AutoLocator, AxisError, AxisRange};
use std::borrow::Cow;

/// Multipliers of each integer power of a logarithm base.
#[derive(Debug, Clone, PartialEq)]
pub enum LogSubs {
    /// Intermediate integers, omitted when the view has too many decades.
    Auto,
    /// Intermediate integers including one, or just major ticks on wide views.
    All,
    /// Explicit multipliers; their input order and duplicates are preserved.
    Values(Vec<f64>),
}

/// Device-independent Matplotlib 3.11.2 logarithmic tick selection.
#[derive(Debug, Clone)]
pub struct LogLocator {
    base: f64,
    subs: LogSubs,
    numticks: Option<usize>,
    tick_space: Option<usize>,
    classic: bool,
    budget: LogTickBudget,
}

impl LogLocator {
    /// Create a locator. Explicit multipliers must be finite values. As upstream does, zero and
    /// negative multipliers remain available for the axis to filter by scale.
    pub fn new(base: f64, subs: LogSubs) -> Result<Self, AxisError> {
        validate_base(base)?;
        if let LogSubs::Values(values) = &subs
            && values.iter().any(|v| !v.is_finite())
        {
            return Err(AxisError::InvalidParameter { name: "log subs" });
        }
        Ok(Self {
            base,
            subs,
            numticks: None,
            tick_space: None,
            classic: false,
            budget: LogTickBudget::default(),
        })
    }

    /// Set an explicit requested number of major ticks, or automatic capacity.
    pub fn set_numticks(&mut self, count: Option<usize>) -> Result<(), AxisError> {
        if count.is_some_and(|n| n == 0) {
            return Err(AxisError::InvalidParameter {
                name: "log numticks",
            });
        }
        self.numticks = count;
        Ok(())
    }

    /// Configure an explicit resource policy. Default has no tick-count ceiling.
    pub fn set_budget(&mut self, budget: LogTickBudget) {
        self.budget = budget;
    }

    /// Set the layout-provided capacity. Automatic mode clamps it to 2..=9.
    /// `None` means no associated axis, whose capacity defaults to nine.
    pub fn set_tick_space(&mut self, count: Option<usize>) {
        self.tick_space = count;
    }

    /// Select the upstream classic stride policy; defaults to false.
    /// Pass the resolved upstream numticks separately (classic defaults to 15).
    pub fn set_classic(&mut self, classic: bool) {
        self.classic = classic;
    }

    /// Expand an initial/degenerate log interval using the shared native range
    /// policy. The boolean reports the upstream no-positive-data warning.
    pub fn nonsingular(
        &self,
        limits: [f64; 2],
        minimum_positive: Option<f64>,
    ) -> Result<(f64, f64, bool), AxisError> {
        crate::solve::axis::interval::log_nonsingular(
            limits[0],
            limits[1],
            self.base,
            minimum_positive,
        )
    }

    /// Apply logarithmic view limits, optionally rounding to outer decades.
    /// Shares the implementation used by native autoscale range owners.
    pub fn view_limits(
        &self,
        view: AxisRange,
        minimum_positive: Option<f64>,
        round_numbers: bool,
    ) -> Result<AxisRange, AxisError> {
        crate::solve::axis::interval::log_view_limits(
            view,
            self.base,
            minimum_positive,
            round_numbers,
        )
    }

    /// Log view expansion accepting nonfinite inputs at the locator boundary.
    pub fn view_limits_raw(
        &self,
        limits: [f64; 2],
        minimum_positive: Option<f64>,
        round_numbers: bool,
    ) -> Result<AxisRange, AxisError> {
        crate::solve::axis::interval::log_view_limits_raw(
            limits,
            self.base,
            minimum_positive,
            round_numbers,
        )
    }

    /// Compute locations, including the upstream out-of-view guard decades.
    ///
    /// `minimum_positive` is the native shared-range owner's minimum positive
    /// datum. It is used only when the first endpoint is nonpositive. Returned
    /// locations preserve explicit multiplier order rather than sorting it.
    pub fn tick_values(
        &self,
        view: AxisRange,
        minimum_positive: Option<f64>,
    ) -> Result<Vec<f64>, AxisError> {
        let mut low = view.min();
        let mut high = view.max();
        if low <= 0.0 {
            low = minimum_positive.unwrap_or(low);
        }
        if low <= 0.0 || !low.is_finite() {
            return Err(AxisError::InvalidParameter {
                name: "positive log range",
            });
        }
        if high < low {
            std::mem::swap(&mut low, &mut high);
        }
        if low <= 0.0 {
            return Err(AxisError::InvalidParameter {
                name: "positive log range",
            });
        }
        let log = |x: f64| {
            if self.base == 10.0 {
                x.log10()
            } else if self.base == 2.0 {
                x.log2()
            } else {
                x.ln() / self.base.ln()
            }
        };
        let (efmin, efmax) = (log(low), log(high));
        // Integer exponent arithmetic must be representable before allocation.
        if !efmin.is_finite()
            || !efmax.is_finite()
            || efmin.abs().max(efmax.abs()) > (i128::MAX / 8) as f64
        {
            return Err(AxisError::NumericLimit {
                operation: "log exponent",
            });
        }
        let (emin, emax) = (efmin.ceil() as i128, efmax.floor() as i128);
        let available = emax - emin + 1;
        let subs = match &self.subs {
            LogSubs::Values(values) => Cow::Borrowed(values.as_slice()),
            mode if available >= 10 || self.base < 3.0 => {
                if matches!(mode, LogSubs::Auto) {
                    return Ok(Vec::new());
                }
                Cow::Borrowed(&[1.0][..])
            }
            mode => {
                let first = if matches!(mode, LogSubs::Auto) {
                    2.0
                } else {
                    1.0
                };
                let count = (self.base - first).ceil().max(0.0);
                let mut values = self
                    .budget
                    .reserve::<f64>(LogTickBudget::count(count, "log subs")?, "log subs")?;
                values.extend((0..count as usize).map(|i| first + i as f64));
                Cow::Owned(values)
            }
        };
        let mut requested =
            self.numticks
                .unwrap_or_else(|| self.tick_space.unwrap_or(9).clamp(2, 9)) as i128;
        let stride;
        let decades;
        if self.classic {
            if requested == 1 {
                return Err(AxisError::InvalidParameter {
                    name: "classic log numticks",
                });
            }
            stride = (((available - 1) as f64 / (requested - 1) as f64).ceil() as i128).max(1);
            decades = exponents(emin - stride, emax + stride + 1, stride, self.budget)?;
        } else {
            let initial_stride = floor_div(available, requested + 1) + 1;
            if initial_stride == 0 {
                return Err(AxisError::NumericLimit {
                    operation: "log locator stride",
                });
            }
            let feasible = -floor_div(-available, initial_stride);
            if feasible > requested + 1 {
                return Err(AxisError::NumericLimit {
                    operation: "log locator tick request",
                });
            }
            if feasible <= requested {
                requested = feasible;
            }
            if requested == 0 {
                decades = vec![emin - 1, emax + 1];
                stride = decades[1] - decades[0];
            } else if requested == 1 {
                let middle = ((efmin + efmax) / 2.0).round_ties_even() as i128;
                stride = (middle - (emin - 1)).max((emax + 1) - middle);
                decades = vec![middle - stride, middle, middle + stride];
            } else {
                let mut step = floor_div(available - 1, requested - 1);
                if (step as f64) < available as f64 / requested as f64 {
                    step = floor_div(available, requested);
                }
                stride = step;
                if stride == 0 {
                    return Err(AxisError::NumericLimit {
                        operation: "log locator stride",
                    });
                }
                let offset_low = (available - stride * requested).max(0);
                let offset_high = (available - stride * (requested - 1)).min(stride);
                let aligned = -emin - floor_div(-emin, stride) * stride;
                let offset = if aligned >= offset_low && aligned < offset_high {
                    aligned
                } else {
                    offset_low
                };
                decades = exponents(
                    emin + offset - stride,
                    emax + stride + 1,
                    stride,
                    self.budget,
                )?;
            }
        }
        let minor = subs.len() > 1 || subs.first().is_some_and(|s| *s != 1.0);
        let mut ticks;
        if minor {
            if stride == 1 || available <= 1 {
                if emin - 1 > emax {
                    return Err(AxisError::NumericLimit {
                        operation: "empty log minor decades",
                    });
                }
                let count = (available + 1).max(0) as u128 * subs.len() as u128;
                ticks = self.budget.reserve(count, "log minor ticks")?;
                for exponent in emin - 1..=emax {
                    let power = self.base.powf(exponent as f64);
                    for multiplier in subs.iter() {
                        ticks.push(power * multiplier);
                    }
                }
            } else {
                ticks = Vec::new();
            }
        } else {
            ticks = self
                .budget
                .reserve(decades.len() as u128, "log major ticks")?;
            ticks.extend(
                decades
                    .iter()
                    .map(|exponent| self.base.powf(*exponent as f64)),
            );
        }
        if subs.len() > 1
            && stride == 1
            && decades.len() as i128 - 2
                + ticks.iter().filter(|t| low <= **t && **t <= high).count() as i128
                <= 1
        {
            // This AutoLocator is intentionally unattached upstream: capacity 9.
            let result = AutoLocator::new().tick_values(AxisRange::new(low, high)?)?;
            self.budget
                .check::<f64>(result.len() as u128, "log fallback ticks")?;
            return Ok(result);
        }
        if ticks.iter().any(|t| !t.is_finite()) {
            return Err(AxisError::NumericLimit {
                operation: "log tick power",
            });
        }
        Ok(ticks)
    }
}

fn floor_div(a: i128, b: i128) -> i128 {
    let q = a / b;
    if a % b != 0 && (a < 0) != (b < 0) {
        q - 1
    } else {
        q
    }
}

fn exponents(
    first: i128,
    stop: i128,
    stride: i128,
    budget: LogTickBudget,
) -> Result<Vec<i128>, AxisError> {
    if stride == 0 {
        return Err(AxisError::NumericLimit {
            operation: "log locator stride",
        });
    }
    let count = if stride > 0 && first < stop {
        (stop - first - 1) / stride + 1
    } else if stride < 0 && first > stop {
        (first - stop - 1) / -stride + 1
    } else {
        0
    };
    let mut values = budget.reserve(count as u128, "log decades")?;
    values.extend((0..count).map(|i| first + i * stride));
    Ok(values)
}
