//! Plain positional and percentage labels with explicit global formatting policy.
use super::{AxisError, AxisRange, TickBudget};
use std::fmt::Write;

/// Builtin labels whose output does not depend on font metrics.
#[derive(Debug, Clone, Copy)]
pub enum PlainFormatter<'a> {
    /// Empty labels at every position.
    Null,
    /// Positional labels; the separately declared offset belongs to axis layout.
    Fixed(&'a [String]),
    /// Percentage conversion with view-dependent or explicitly declared precision.
    Percent(PercentFormatter<'a>),
}
impl PlainFormatter<'_> {
    /// Format a complete tick vector in caller order.
    pub fn format(
        self,
        locations: &[f64],
        view: AxisRange,
        budget: TickBudget,
    ) -> Result<Vec<String>, AxisError> {
        let mut labels = budget.reserve(locations.len() as u128, "plain tick labels")?;
        for (index, &value) in locations.iter().enumerate() {
            labels.push(match self {
                Self::Null => String::new(),
                Self::Fixed(sequence) => sequence.get(index).cloned().unwrap_or_default(),
                Self::Percent(formatter) => formatter.label(value, view)?,
            });
        }
        Ok(labels)
    }
}

/// Standard percent formatting inputs, including explicit rc policy.
#[derive(Debug, Clone, Copy)]
pub struct PercentFormatter<'a> {
    /// Data value corresponding to 100 percent; must be nonzero.
    pub maximum: f64,
    /// Decimal places, or view-dependent automatic precision.
    pub decimals: Option<usize>,
    /// Literal suffix, normally `%`; None is represented by an empty string.
    pub symbol: &'a str,
    /// Apply the standard Unicode minus replacement to the complete result.
    pub unicode_minus: bool,
    /// Whether TeX is enabled in the caller's explicit declaration.
    pub use_tex: bool,
    /// The symbol is already TeX and must not be escaped.
    pub symbol_is_tex: bool,
}
impl PercentFormatter<'_> {
    /// Format one value using the current directed view's absolute span.
    pub fn label(self, value: f64, view: AxisRange) -> Result<String, AxisError> {
        if self.maximum == 0.0 {
            return Err(AxisError::InvalidParameter {
                name: "percent maximum",
            });
        }
        let percent = 100.0 * (value / self.maximum);
        let decimals = if let Some(decimals) = self.decimals {
            decimals
        } else {
            let span = 100.0 * (view.span() / self.maximum);
            if span <= 0.0 {
                0
            } else {
                let digits = (2.0 - (2.0 * span).log10()).ceil();
                if !digits.is_finite() {
                    return Err(AxisError::NumericLimit {
                        operation: "percent automatic precision",
                    });
                }
                digits.clamp(0.0, 5.0) as usize
            }
        };
        // f64 fixed notation has at most 309 integral digits; reserve before
        // formatting to make excessive declared precision a recoverable failure.
        let capacity = decimals
            .checked_add(320)
            .and_then(|n| {
                self.symbol
                    .len()
                    .checked_mul(2)
                    .and_then(|s| n.checked_add(s))
            })
            .filter(|n| *n <= isize::MAX as usize)
            .ok_or(AxisError::CapacityOverflow {
                operation: "percent label",
            })?;
        let mut label = String::new();
        label
            .try_reserve_exact(capacity)
            .map_err(|_| AxisError::Allocation {
                operation: "percent label",
            })?;
        if percent.is_nan() {
            label.push_str("nan");
        } else if percent == f64::INFINITY {
            label.push_str("inf");
        } else if percent == f64::NEG_INFINITY {
            label.push_str("-inf");
        } else {
            write!(label, "{percent:.decimals$}").map_err(|_| AxisError::Allocation {
                operation: "percent label",
            })?;
        }
        for c in self.symbol.chars() {
            if self.use_tex && !self.symbol_is_tex && "\\#$%&~_^{}".contains(c) {
                label.push('\\');
            }
            label.push(c);
        }
        if self.unicode_minus {
            label = label.replace('-', "−");
        }
        Ok(label)
    }
}
#[cfg(test)]
#[path = "plain_formatter/tests.rs"]
mod tests;
