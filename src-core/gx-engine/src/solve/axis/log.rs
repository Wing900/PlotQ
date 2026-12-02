//! Native logarithmic locators and scientific labels.
//!
//! Semantics are compared with local Matplotlib 3.11.2 ticker.py by an
//! independent fixture generator. No Python object or renderer is consulted.
//! The caller supplies tick capacity and view limits explicitly. Supported
//! logarithm bases are positive finite values other than one; source coordinates are
//! positive. Symmetrical-log policy belongs to a separate scale contract.

#[path = "log_formatter.rs"]
mod formatter;
#[path = "log_locator.rs"]
mod locator;

pub use super::budget::TickBudget as LogTickBudget;
pub use formatter::{LogFormatter, LogFormatterSciNotation, LogLabelStyle};
pub(super) use formatter::general_six;
pub use locator::{LogLocator, LogSubs};

use super::AxisError;

fn validate_base(base: f64) -> Result<(), AxisError> {
    if !base.is_finite() || base <= 0.0 || base == 1.0 {
        Err(AxisError::InvalidParameter { name: "log base" })
    } else {
        Ok(())
    }
}

fn close_to_integer(value: f64) -> bool {
    let rounded = value.round_ties_even();
    (value - rounded).abs() <= 1e-9 * value.abs().max(rounded.abs())
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
