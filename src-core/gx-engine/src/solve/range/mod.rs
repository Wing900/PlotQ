//! Native data bounds and built-in linear/log autoscaling.
//!
//! Data owners compute a summary on input replacement and retain that summary.
//! Shared-axis owners merge summaries, so view-only changes never scan points.
//! This module owns no objects, revisions or cache; the Figure input transaction
//! owns those lifetimes and publishes a solution only after frame acceptance.

use super::{AxisError, AxisRange, axis::interval::nonsingular, scale::Scale};

/// Finite data limits and the smallest strictly positive sample.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DataBounds {
    low: f64,
    high: f64,
    min_positive: f64,
}

impl Default for DataBounds {
    fn default() -> Self {
        Self {
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            min_positive: f64::INFINITY,
        }
    }
}

impl DataBounds {
    /// Reduce unmasked data once, during input replacement or explicit relim.
    /// Nonfinite samples are ignored, matching Matplotlib data-limit updates.
    pub fn from_values(values: impl IntoIterator<Item = f64>) -> Self {
        let mut bounds = Self::default();
        for value in values {
            bounds.include(value);
        }
        bounds
    }

    /// Extend a data summary with a finite sample.
    pub fn include(&mut self, value: f64) {
        if value.is_finite() {
            self.low = self.low.min(value);
            self.high = self.high.max(value);
            if value > 0.0 {
                self.min_positive = self.min_positive.min(value);
            }
        }
    }

    /// Combine summaries from live sources or shared axes in constant time.
    /// Relim after removal starts from an empty summary and merges survivors.
    pub fn merge(&mut self, other: Self) {
        self.low = self.low.min(other.low);
        self.high = self.high.max(other.high);
        self.min_positive = self.min_positive.min(other.min_positive);
    }

    /// Sorted limits, absent when no finite sample has been received.
    pub fn limits(self) -> Option<[f64; 2]> {
        self.low.is_finite().then_some([self.low, self.high])
    }

    /// Smallest positive sample, absent when none has been received.
    pub fn min_positive(self) -> Option<f64> {
        self.min_positive.is_finite().then_some(self.min_positive)
    }
}

/// Declaration consumed by one shared range owner.
#[derive(Debug, Clone, Copy)]
pub struct RangeRequest<'a> {
    /// Current view, including its orientation.
    pub current: AxisRange,
    /// Whether this axis permits autoscaling.
    pub autoscale: bool,
    /// Preserve an explicitly mutated view when all sources are empty.
    pub explicit_view: bool,
    /// Built-in linear or log scale.
    pub scale: Scale,
    /// Relative transformed-space margin; finite and greater than -0.5.
    pub margin: f64,
    /// Shared sources' sticky coordinates; need not be sorted.
    pub sticky: &'a [f64],
}

/// Native range result and diagnostics for the host event/warning boundary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeSolution {
    /// View limits in the original orientation.
    pub view: AxisRange,
    /// True exactly when the view endpoints changed.
    pub changed: bool,
    /// Nonempty log data contained no positive values; defaults were used.
    pub nonpositive_log_data: bool,
}

/// Solve the data autolimit policy (the Matplotlib default).
///
/// The caller supplies merged bounds for one shared owner. Locator-driven
/// `round_numbers` expansion belongs to the locator's view-limit stage and
/// must run after this operation, before publishing the owner result.
pub fn autoscale(
    bounds: DataBounds,
    request: RangeRequest<'_>,
) -> Result<RangeSolution, AxisError> {
    if !request.margin.is_finite() || request.margin <= -0.5 {
        return Err(AxisError::InvalidParameter { name: "margin" });
    }
    let unchanged = RangeSolution {
        view: request.current,
        changed: false,
        nonpositive_log_data: false,
    };
    if !request.autoscale || bounds.limits().is_none() && request.explicit_view {
        return Ok(unchanged);
    }
    let (mut low, mut high, warning) = initial_limits(bounds, request.scale)?;
    let tolerance = 1e-5 * (high - low).abs();
    let mut sticky_low = f64::NEG_INFINITY;
    let mut sticky_high = f64::INFINITY;
    if request.margin != 0.0 {
        for &value in request.sticky {
            if !value.is_finite() || matches!(request.scale, Scale::Log(_)) && value <= 0.0 {
                continue;
            }
            if value < low + tolerance {
                sticky_low = sticky_low.max(value);
            }
            if value >= high - tolerance {
                sticky_high = sticky_high.min(value);
            }
        }
    }
    let transformed_low = request.scale.forward(low)?;
    let transformed_high = request.scale.forward(high)?;
    let delta = (transformed_high - transformed_low) * request.margin;
    let delta = if delta.is_finite() { delta } else { 0.0 };
    low = request
        .scale
        .inverse(transformed_low - delta)?
        .max(sticky_low);
    high = request
        .scale
        .inverse(transformed_high + delta)?
        .min(sticky_high);
    // set_bound preserves the existing orientation even when a decreasing
    // logarithm base makes the locator return descending nonsingular limits.
    if low > high {
        std::mem::swap(&mut low, &mut high);
    }
    let view = if request.current.is_reversed() {
        AxisRange::new(high, low)?
    } else {
        AxisRange::new(low, high)?
    };
    Ok(RangeSolution {
        view,
        changed: view != request.current,
        nonpositive_log_data: warning,
    })
}

fn initial_limits(bounds: DataBounds, scale: Scale) -> Result<(f64, f64, bool), AxisError> {
    let limits = bounds.limits();
    match scale {
        Scale::Linear => {
            let [low, high] = limits.unwrap_or([f64::NEG_INFINITY, f64::INFINITY]);
            let (low, high) = nonsingular(low, high, 0.05, 1e-15)?;
            Ok((low, high, false))
        }
        Scale::Log(log) => {
            let Some([mut low, mut high]) = limits else {
                return Ok((1.0, 10.0, false));
            };
            if high <= 0.0 {
                return Ok((1.0, 10.0, true));
            }
            if low <= 0.0 {
                low = bounds.min_positive().unwrap_or(1e-300);
            }
            if low == high {
                let exponent = low.ln() / log.base().ln();
                let below = log.base().powf(exponent.floor());
                let above = log.base().powf(exponent.ceil());
                low = if below == low {
                    below / log.base()
                } else {
                    below
                };
                high = if above == high {
                    above * log.base()
                } else {
                    above
                };
            }
            Ok((low, high, false))
        }
    }
}

#[cfg(test)]
mod tests;
