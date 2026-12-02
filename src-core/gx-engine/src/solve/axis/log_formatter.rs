#[path = "log_formatter/styles.rs"]
mod styles;
pub use styles::{LogFormatter, LogLabelStyle};

use super::{LogTickBudget, close_to_integer, validate_base};
use crate::solve::axis::{AxisError, AxisRange};

/// Scientific numeric MathText strings for a positive logarithmic axis.
///
/// Label selection follows `LogFormatterSciNotation.set_locs` using view limits,
/// independently of locator density. The output is syntax for the native numeric
/// text service, not a request to execute a Python MathText parser.
#[derive(Debug, Clone)]
pub struct LogFormatterSciNotation {
    base: f64,
    label_only_base: bool,
    minor_thresholds: (f64, f64),
    min_exponent: f64,
    budget: LogTickBudget,
    linear_threshold: Option<f64>,
}

impl LogFormatterSciNotation {
    /// Construct the default (1, 0.4) minor-label threshold policy.
    pub fn new(base: f64) -> Result<Self, AxisError> {
        validate_base(base)?;
        Ok(Self {
            base,
            label_only_base: false,
            minor_thresholds: (1.0, 0.4),
            min_exponent: 0.0,
            budget: LogTickBudget::default(),
            linear_threshold: None,
        })
    }

    /// Supply a symlog threshold explicitly, including one resolved from the axis transform.
    pub fn set_linear_threshold(&mut self, threshold: Option<f64>) -> Result<(), AxisError> {
        if threshold.is_some_and(|t| !t.is_finite() || t <= 0.0) {
            return Err(AxisError::InvalidParameter {
                name: "log formatter linear threshold",
            });
        }
        self.linear_threshold = threshold;
        Ok(())
    }

    /// Configure an explicit output/workspace budget; default has no ceiling.
    pub fn set_budget(&mut self, budget: LogTickBudget) {
        self.budget = budget;
    }

    /// Suppress locations that are not integer powers of the base.
    pub fn set_label_only_base(&mut self, value: bool) {
        self.label_only_base = value;
    }

    /// Set the major-tick and decade-span thresholds. Positive infinity disables
    /// filtering, as used for colorbars. NaN thresholds are rejected atomically.
    pub fn set_minor_thresholds(&mut self, thresholds: (f64, f64)) -> Result<(), AxisError> {
        if thresholds.0.is_nan() || thresholds.1.is_nan() {
            return Err(AxisError::InvalidParameter {
                name: "log minor thresholds",
            });
        }
        self.minor_thresholds = thresholds;
        Ok(())
    }

    /// Supply `axes.formatter.min_exponent` explicitly; no global state is read.
    pub fn set_min_exponent(&mut self, value: f64) -> Result<(), AxisError> {
        if !value.is_finite() {
            return Err(AxisError::InvalidParameter {
                name: "log min exponent",
            });
        }
        self.min_exponent = value;
        Ok(())
    }

    /// Format locations with the axis's current view-dependent minor policy.
    /// Empty strings represent suppressed labels; output order matches input.
    pub fn format(&self, locations: &[f64], view: AxisRange) -> Result<Vec<String>, AxisError> {
        self.format_kind(locations, view, LogLabelStyle::Scientific, true)
    }

    /// Coefficients published by standard `set_locs`; None disables filtering.
    pub fn sublabels(&self, view: AxisRange) -> Result<Option<Vec<f64>>, AxisError> {
        Ok(match self.selection(view)? {
            Selection::Unfiltered => None,
            Selection::Powers => Some(vec![1.0]),
            Selection::Subset(values) => Some(values),
            Selection::Integers(last) => {
                let count = LogTickBudget::count(last, "log coefficient state")?;
                let mut values = self.budget.reserve(count, "log coefficient state")?;
                values.extend((1..=count as usize).map(|v| v as f64));
                Some(values)
            }
        })
    }

    fn format_kind(
        &self,
        locations: &[f64],
        view: AxisRange,
        kind: LogLabelStyle,
        unicode_minus: bool,
    ) -> Result<Vec<String>, AxisError> {
        let selection = self.selection(view)?;
        let mut result = self.budget.reserve(locations.len() as u128, "log labels")?;
        for (index, &x) in locations.iter().enumerate() {
            if !x.is_finite() {
                return Err(AxisError::NonFiniteTick { index });
            }
            result.push(self.label(x, &selection, kind, Some(view), unicode_minus)?);
        }
        Ok(result)
    }

    /// Format a single location before a view has been installed. This matches
    /// the upstream formatter's initial state, which has no minor filtering.
    pub fn format_unfiltered(&self, value: f64) -> Result<String, AxisError> {
        if !value.is_finite() {
            return Err(AxisError::NonFiniteTick { index: 0 });
        }
        self.label(
            value,
            &Selection::Unfiltered,
            LogLabelStyle::Scientific,
            None,
            true,
        )
    }

    fn selection(&self, view: AxisRange) -> Result<Selection, AxisError> {
        if self.minor_thresholds.0.is_infinite() {
            return Ok(Selection::Unfiltered);
        }
        let (low, high) = view.sorted();
        if self.linear_threshold.is_none() && low <= 0.0 {
            return Ok(Selection::Powers);
        }
        // Formatter intentionally uses natural logs, unlike LogLocator's
        // specialized base-2/base-10 logarithm. Preserve that distinction.
        let (count, span) = if let Some(threshold) = self.linear_threshold {
            let mut count = 0.0;
            let mut span = 0.0;
            if low < -threshold {
                let rhs = high.min(-threshold);
                count += (rhs.abs().ln() / self.base.ln()).floor()
                    - (low.abs().ln() / self.base.ln()).next_down().floor();
                span += (low / rhs).ln() / self.base.ln();
            }
            if high > threshold {
                let lhs = low.max(threshold);
                count += (high.ln() / self.base.ln()).floor()
                    - (lhs.ln() / self.base.ln()).next_down().floor();
                span += (high / lhs).ln() / self.base.ln();
            }
            (count, span)
        } else {
            let lmin = low.ln() / self.base.ln();
            let lmax = high.ln() / self.base.ln();
            (lmax.floor() - lmin.next_down().floor(), (lmax - lmin).abs())
        };
        if count > self.minor_thresholds.0 {
            return Ok(Selection::Powers);
        }
        if span > self.minor_thresholds.1 {
            let segments = (self.base.trunc() / 2.0).floor();
            let count = LogTickBudget::count(segments + 1.0, "log coefficient subset")?;
            let mut values = self.budget.reserve(count, "log coefficient subset")?;
            values.extend((0..count as usize).map(|i| {
                if segments == 0.0 {
                    1.0
                } else {
                    self.base.powf(i as f64 / segments).round_ties_even()
                }
            }));
            Ok(Selection::Subset(values))
        } else {
            // np.arange(1, base + 1) may include ceil(base) for fractional bases.
            Ok(Selection::Integers(self.base.ceil()))
        }
    }

    fn label(
        &self,
        value: f64,
        selection: &Selection,
        kind: LogLabelStyle,
        view: Option<AxisRange>,
        unicode_minus: bool,
    ) -> Result<String, AxisError> {
        if value == 0.0 {
            return Ok(
                if matches!(kind, LogLabelStyle::Plain | LogLabelStyle::Exponent) {
                    "0"
                } else {
                    r"$\mathdefault{0}$"
                }
                .to_owned(),
            );
        }
        let sign = if value < 0.0 { "-" } else { "" };
        let x = value.abs();
        let fx = x.ln() / self.base.ln();
        if !fx.is_finite() {
            return Err(AxisError::NumericLimit {
                operation: "log label exponent",
            });
        }
        let decade = close_to_integer(fx);
        let exponent = if decade {
            fx.round_ties_even()
        } else {
            fx.floor()
        };
        let exponent = if exponent == 0.0 { 0.0 } else { exponent };
        let coefficient = self.base.powf(fx - exponent);
        let rounded = coefficient.round_ties_even();
        if self.label_only_base && !decade || !selection.contains(rounded) {
            return Ok(String::new());
        }
        if matches!(kind, LogLabelStyle::Plain | LogLabelStyle::Exponent) {
            return styles::plain_label(kind, x, fx, self.base, view, unicode_minus);
        }
        let base = if self.base.fract() == 0.0 {
            format!("{:.0}", self.base)
        } else {
            python_float(self.base)
        };
        let fx = if decade { exponent } else { fx };
        let body = if fx.abs() < self.min_exponent {
            general_six(x)
        } else if decade {
            format!("{base}^{{{exponent:.0}}}")
        } else if kind == LogLabelStyle::Mathtext {
            format!("{base}^{{{fx:.2}}}")
        } else {
            let coefficient = if close_to_integer(coefficient) {
                rounded
            } else {
                coefficient
            };
            format!(
                "{}\\times{base}^{{{exponent:.0}}}",
                general_six(coefficient)
            )
        };
        Ok(format!("$\\mathdefault{{{sign}{body}}}$"))
    }
}

enum Selection {
    Unfiltered,
    Powers,
    Subset(Vec<f64>),
    Integers(f64),
}

impl Selection {
    fn contains(&self, coefficient: f64) -> bool {
        match self {
            Self::Unfiltered => true,
            Self::Powers => coefficient == 1.0,
            Self::Subset(values) => values.contains(&coefficient),
            Self::Integers(last) => coefficient >= 1.0 && coefficient <= *last,
        }
    }
}

fn trim_fraction(value: &str) -> &str {
    if value.contains('.') {
        value.trim_end_matches('0').trim_end_matches('.')
    } else {
        value
    }
}

// Python's %g uses six significant digits and an exponent with a sign and at
// least two digits. Round first, then choose fixed/scientific representation.
pub(in crate::solve::axis) fn general_six(value: f64) -> String {
    let scientific = format!("{value:.5e}");
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..6).contains(&exponent) {
        format!("{}e{exponent:+03}", trim_fraction(mantissa))
    } else {
        let fixed = format!("{:.*}", (5 - exponent).max(0) as usize, value);
        trim_fraction(&fixed).to_owned()
    }
}

fn python_float(value: f64) -> String {
    if value >= 1e16 {
        let scientific = format!("{value:e}");
        let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
        let exponent: i32 = exponent.parse().unwrap_or(0);
        format!("{mantissa}e{exponent:+03}")
    } else {
        value.to_string()
    }
}
