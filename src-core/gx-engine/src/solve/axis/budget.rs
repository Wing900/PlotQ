//! Explicit axis resource policy; no implicit 1000-tick ceiling.
use crate::solve::axis::AxisError;

/// Optional application budget for locations and formatter coefficient workspace.
///
/// Default construction imposes no policy ceiling. Checked addressable capacity
/// and fallible allocation remain mandatory even when the limit is disabled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickBudget {
    /// Maximum entries permitted in each output/workspace vector; `None` is
    /// limited only by the address space and allocator.
    pub max_ticks: Option<usize>,
}

impl TickBudget {
    pub(in crate::solve::axis) fn check<T>(
        self,
        count: u128,
        operation: &'static str,
    ) -> Result<usize, AxisError> {
        if self.max_ticks.is_some_and(|limit| count > limit as u128) {
            return Err(AxisError::TickLimitExceeded {
                limit: self.max_ticks.unwrap_or(0),
            });
        }
        let capacity =
            usize::try_from(count).map_err(|_| AxisError::CapacityOverflow { operation })?;
        let bytes = capacity
            .checked_mul(std::mem::size_of::<T>())
            .filter(|bytes| *bytes <= isize::MAX as usize)
            .ok_or(AxisError::CapacityOverflow { operation })?;
        let _ = bytes;
        Ok(capacity)
    }

    pub(in crate::solve::axis) fn reserve<T>(
        self,
        count: u128,
        operation: &'static str,
    ) -> Result<Vec<T>, AxisError> {
        let capacity = self.check::<T>(count, operation)?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(capacity)
            .map_err(|_| AxisError::Allocation { operation })?;
        Ok(values)
    }

    pub(in crate::solve::axis) fn count(
        value: f64,
        operation: &'static str,
    ) -> Result<u128, AxisError> {
        if !value.is_finite() || value < 0.0 || value >= u128::MAX as f64 {
            Err(AxisError::CapacityOverflow { operation })
        } else {
            Ok(value as u128)
        }
    }
}
