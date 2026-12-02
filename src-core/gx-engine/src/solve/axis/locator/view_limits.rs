//! Locator-owned autolimit expansion, sharing raw tick selection.

use super::{AutoLocator, AxisError, AxisRange, MaxNLocator, nonsingular};

impl MaxNLocator {
    /// Expand the view using this locator's symmetric/integer/step semantics.
    /// Pruning changes visible ticks only and never removes a view boundary.
    pub fn view_limits(
        &self,
        view: AxisRange,
        round_numbers: bool,
    ) -> Result<AxisRange, AxisError> {
        let (mut low, mut high) = view.sorted();
        if self.symmetric {
            let magnitude = low.abs().max(high.abs());
            low = -magnitude;
            high = magnitude;
        }
        let (low, high) = nonsingular(low, high, 1e-12, 1e-13)?;
        if round_numbers {
            let ticks = self.raw_ticks(low, high, self.nbins, true)?;
            AxisRange::new(ticks[0], ticks[ticks.len() - 1])
        } else {
            AxisRange::new(low, high)
        }
    }

    /// Locate ticks with the explicit axes autolimit policy.
    ///
    /// The existing `tick_values` method retains the data-mode default.
    pub fn tick_values_with_rounding(
        &self,
        view: AxisRange,
        round_numbers: bool,
    ) -> Result<Vec<f64>, AxisError> {
        let (mut low, mut high) = view.sorted();
        if self.symmetric {
            let magnitude = low.abs().max(high.abs());
            low = -magnitude;
            high = magnitude;
        }
        let (low, high) = nonsingular(low, high, 1e-13, 1e-14)?;
        let mut ticks = self.raw_ticks(low, high, self.nbins, round_numbers)?;
        super::apply_prune(&mut ticks, self.prune);
        if ticks.len() >= super::MAX_TICKS {
            return Err(AxisError::TickLimitExceeded {
                limit: super::MAX_TICKS,
            });
        }
        Ok(ticks)
    }
}

impl AutoLocator {
    /// Select view limits using the caller-provided tick capacity.
    pub fn view_limits(
        &self,
        view: AxisRange,
        round_numbers: bool,
    ) -> Result<AxisRange, AxisError> {
        self.locator.view_limits(view, round_numbers)
    }

    /// Locate ticks using an explicit data or round-numbers policy.
    pub fn tick_values_with_rounding(
        &self,
        view: AxisRange,
        round_numbers: bool,
    ) -> Result<Vec<f64>, AxisError> {
        self.locator.tick_values_with_rounding(view, round_numbers)
    }
}
