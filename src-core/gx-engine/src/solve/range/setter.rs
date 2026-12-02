//! Standard Axis setter numerical stages, independent of callback publication.
use crate::solve::scale::builtin::BuiltinTransform;
use crate::solve::{
    AxisError,
    axis::{LogitLocator, interval},
};

/// Locator-specific singular interval policy; all other builtin locators use Default.
#[derive(Clone, Copy, Debug)]
pub enum LocatorExpansion {
    /// Standard base Locator expansion.
    Default,
    /// DateLocator threshold expansion in days.
    Date {
        /// Days per configured recurrence unit.
        unit_days: f64,
        /// Number of recurrence units between ticks.
        interval: f64,
        /// Unix origin expressed relative to the configured date epoch.
        unix_origin: f64,
    },
    /// AutoDateLocator expands identical dates by two years on each side.
    AutoDate {
        /// Unix origin expressed relative to the configured date epoch.
        unix_origin: f64,
    },
    /// LogLocator expansion uses its own base, independently of the Axis scale.
    Log {
        /// Locator base.
        base: f64,
        /// Shared data minimum positive value.
        minimum_positive: Option<f64>,
    },
    /// LogitLocator expansion.
    Logit {
        /// Shared data minimum positive value.
        minimum_positive: Option<f64>,
    },
}

/// Diagnostics emitted at the standard locator callback boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpansionWarning {
    /// LogLocator received no positive data.
    NoPositiveData,
    /// LogitLocator received no data in the open unit interval.
    NoProbabilityData,
}

/// Expanded interval and optional deferred warning.
#[derive(Clone, Copy, Debug)]
pub struct ExpandedLimits {
    /// Finite endpoints in locator order.
    pub limits: [f64; 2],
    /// Warning to publish before the subsequent scale limiter callback.
    pub warning: Option<ExpansionWarning>,
}

impl LocatorExpansion {
    /// Expand input limits without changing any artist/registry state.
    pub fn expand(self, limits: [f64; 2]) -> Result<ExpandedLimits, AxisError> {
        let [low, high] = limits;
        let (limits, warning) = match self {
            Self::Date {
                unit_days,
                interval,
                unix_origin,
            } => (
                expand_date(limits, unix_origin, false, 2. * unit_days * interval),
                None,
            ),
            Self::AutoDate { unix_origin } => (expand_date(limits, unix_origin, true, 730.), None),
            Self::Default => {
                let (low, high) = interval::nonsingular(low, high, 0.05, 1e-15)?;
                ([low, high], None)
            }
            Self::Log {
                base,
                minimum_positive,
            } => {
                let (low, high, warn) =
                    interval::log_nonsingular(low, high, base, minimum_positive)?;
                (
                    [low, high],
                    warn.then_some(ExpansionWarning::NoPositiveData),
                )
            }
            Self::Logit { minimum_positive } => {
                let result = LogitLocator {
                    minor: false,
                    bins: 9,
                    minimum_positive,
                }
                .nonsingular(low, high)?;
                (
                    [result.view.min(), result.view.max()],
                    result
                        .warn_no_probability_data
                        .then_some(ExpansionWarning::NoProbabilityData),
                )
            }
        };
        Ok(ExpandedLimits { limits, warning })
    }
}

/// Apply the builtin scale domain policy and restore the requested Axis direction.
pub fn limit_and_direct(
    scale: BuiltinTransform,
    limits: [f64; 2],
    minimum_positive: f64,
    reversed: bool,
) -> [f64; 2] {
    let mut limited = scale.limit_range(limits, minimum_positive);
    // Two-element stable ordering also retains explicit user-locator IEEE values.
    if (reversed && limited[0] < limited[1]) || (!reversed && limited[1] < limited[0]) {
        limited.swap(0, 1);
    }
    limited
}

fn expand_date(limits: [f64; 2], unix_origin: f64, automatic: bool, expansion: f64) -> [f64; 2] {
    if !limits.into_iter().all(f64::is_finite) {
        return [unix_origin, unix_origin + 1.];
    }
    let [mut low, mut high] = limits;
    if high < low {
        std::mem::swap(&mut low, &mut high);
    }
    if if automatic {
        low == high
    } else {
        (high - low).abs() < 1e-6
    } {
        low -= expansion;
        high += expansion;
    }
    [low, high]
}
