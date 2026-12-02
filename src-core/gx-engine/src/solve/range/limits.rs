//! Final locator view-limit stage after data margins and sticky edges.

use super::{
    AxisError, AxisRange, DataBounds, RangeRequest, RangeSolution, Scale, autoscale, initial_limits,
};
use crate::solve::{AutoLocator, MaxNLocator};

/// Major locator declaration used for autoscale view-limit expansion.
#[derive(Debug, Clone, Copy)]
pub enum RangeLocator<'a> {
    /// Built-in AutoLocator with current pixel/font-derived capacity.
    Auto(&'a AutoLocator),
    /// Built-in MaxNLocator with its configured steps and options.
    MaxN(&'a MaxNLocator),
    /// Built-in LogLocator using the range request's logarithm base.
    Log,
}

/// Apply margins followed by optional locator expansion, preserving direction.
/// `tight` skips locator expansion; `round_numbers` selects the explicit rc mode.
pub fn autoscale_with_locator(
    bounds: DataBounds,
    request: RangeRequest<'_>,
    locator: RangeLocator<'_>,
    tight: bool,
    round_numbers: bool,
) -> Result<RangeSolution, AxisError> {
    let mut solution = autoscale(bounds, request)?;
    if tight || !request.autoscale || bounds.limits().is_none() && request.explicit_view {
        return Ok(solution);
    }
    let view = match locator {
        RangeLocator::Auto(locator) => locator.view_limits(solution.view, round_numbers)?,
        RangeLocator::MaxN(locator) => locator.view_limits(solution.view, round_numbers)?,
        RangeLocator::Log => {
            let Scale::Log(log) = request.scale else {
                return Err(AxisError::InvalidParameter {
                    name: "log locator scale",
                });
            };
            crate::solve::axis::interval::log_view_limits(
                solution.view,
                log.base(),
                bounds.min_positive(),
                round_numbers,
            )?
        }
    };
    let (mut low, mut high) = view.sorted();
    // Axis._set_lim applies nonsingular again when rounded limits coincide
    // (possible with log bases below one), before preserving axis direction.
    if low == high {
        let mut summary = DataBounds::from_values([low, high]);
        summary.min_positive = bounds.min_positive;
        let (a, b, _) = initial_limits(summary, request.scale)?;
        low = a.min(b);
        high = a.max(b);
    }
    solution.view = if request.current.is_reversed() {
        AxisRange::new(high, low)?
    } else {
        AxisRange::new(low, high)?
    };
    solution.changed = solution.view != request.current;
    Ok(solution)
}
