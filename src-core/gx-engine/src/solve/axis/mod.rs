//! Independent linear-axis tick location and scalar-label formatting.
//!
//! The implementation follows the relevant behavior of Matplotlib 3.11.2
//! (`ticker.py` `MaxNLocator`/`AutoLocator`/`ScalarFormatter` and
//! `transforms.py` `_nonsingular`) without copying its Python source. The
//! Matplotlib License and upstream identity are recorded in
//! `reports/2026-11-11-linear-axis-ticks.md`.
//!
//! Locators and formatters are independent values. A locator receives an
//! [`AxisRange`] and returns ascending data-space locations. A formatter
//! receives those locations plus the same view range and returns labels
//! together with axis-level offset/scientific-notation information.
//!
//! No global matplotlib state, font metrics, renderer or Python object is
//! accessed. The caller supplies `AutoLocator`'s tick capacity explicitly.

mod budget;
mod category;
pub use category::{CategoryError, CategoryKey, CategoryLookup, category_label, category_integer_label, category_round_integer};
pub use budget::TickBudget;

mod plain_formatter;
pub use plain_formatter::{PercentFormatter, PlainFormatter};

mod logit;
pub use logit::{LogitInterval, LogitLocator};
mod logit_formatter;
pub mod logit_selection;
#[path = "logit_selection/numeric.rs"]
pub mod logit_numeric;
#[path = "logit_selection/integer.rs"]
pub mod logit_integer;
pub use logit_formatter::{LogitFormatter, LogitLabels};
mod engineering;
pub use engineering::{EngineeringFormatter, EngineeringLabels};
mod numeric_locale;
mod presentation;
pub use presentation::{NumberPresentation, NumericLocale};
mod template_error;
pub use template_error::{TemplateError, TemplateErrorKind};
mod format_string;
pub use format_string::{TemplateContext, brace_template, brace_template_context, percent_template};

mod symmetric;
pub use symmetric::{AsinhLocator, SymmetricalLogLocator};

mod basic;
pub use basic::{BasicLocator, fixed_integer_selection, fixed_selection};
mod fixed_complex;
pub use fixed_complex::{ComplexAbsoluteMode, fixed_complex_minimum};

mod error;
mod formatter;
pub mod formatter_stages;
pub mod formatter_offset;
pub mod formatter_order;
pub mod formatter_predicate;
pub(crate) mod interval;
pub use interval::nonsingular as nonsingular_interval;
mod locator;
mod log;

pub use error::AxisError;
pub use formatter::{FormattedTicks, OffsetMode, ScalarFormatter};
pub use locator::{AutoLocator, MAX_TICKS, MaxNLocator, Prune};
pub use log::{
    LogFormatter, LogFormatterSciNotation, LogLabelStyle, LogLocator, LogSubs, LogTickBudget,
};

/// Smallest decimal power supported by the shared f64 helpers (`10^-323`).
pub(crate) const MIN_POWER_OF_TEN: i32 = -323;
/// Largest decimal power supported by the shared f64 helpers (`10^308`).
pub(crate) const MAX_POWER_OF_TEN: i32 = 308;

/// A finite linear view interval, possibly reversed or degenerate.
///
/// `AxisRange` is a view input, not owned data state. Reversed ranges are
/// accepted; locators sort them internally and return ascending locations.
/// A zero span is accepted and expanded by tick locators.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisRange {
    min: f64,
    max: f64,
}

impl AxisRange {
    /// Validate finite endpoints and a finite difference.
    pub fn new(min: f64, max: f64) -> Result<Self, AxisError> {
        if !min.is_finite() || !max.is_finite() {
            return Err(AxisError::NonFiniteRange);
        }
        if !(max - min).is_finite() {
            return Err(AxisError::NonFiniteSpan);
        }
        Ok(Self { min, max })
    }

    /// First endpoint in caller order.
    pub fn min(self) -> f64 {
        self.min
    }

    /// Second endpoint in caller order.
    pub fn max(self) -> f64 {
        self.max
    }

    /// Absolute view span. Zero means a degenerate interval.
    pub fn span(self) -> f64 {
        (self.max - self.min).abs()
    }

    /// Endpoints ordered from smaller to larger.
    pub fn sorted(self) -> (f64, f64) {
        if self.min <= self.max {
            (self.min, self.max)
        } else {
            (self.max, self.min)
        }
    }

    /// Whether the caller supplied the endpoints in descending order.
    pub fn is_reversed(self) -> bool {
        self.max < self.min
    }
}

/// Compute a finite positive `10^exp` within the documented f64 range.
pub(crate) fn power_of_ten(exp: i32) -> Result<f64, AxisError> {
    if !(MIN_POWER_OF_TEN..=MAX_POWER_OF_TEN).contains(&exp) {
        return Err(AxisError::NumericLimit {
            operation: "power of ten",
        });
    }
    // Negative powers must reach subnormal f64 values without first
    // overflowing a positive integer power. Python's `10 ** negative_int`
    // follows the float power path, so `powf` is the closer match there.
    let value = if exp < 0 {
        10.0_f64.powf(exp as f64)
    } else {
        10.0_f64.powi(exp)
    };
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(AxisError::NumericLimit {
            operation: "power of ten",
        })
    }
}
pub mod tick_selection;

#[path="logit_selection/array.rs"]
pub mod logit_array;
#[path = "logit_selection/complex.rs"]
pub mod logit_complex;
