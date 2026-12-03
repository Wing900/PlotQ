//! Continuous built-in autoscale work between observable callback boundaries.
use super::stages::{clamp_sticky, scaled_margin_typed, sticky_choices};
use crate::{
    numeric::{Precision, diagnostics::OperationEvent},
    solve::{AxisError, scale::builtin::BuiltinTransform},
};

/// Owned numerical inputs after locator expansion and sticky selection.
#[derive(Clone, Copy, Debug)]
pub struct AutoscaleBody {
    /// Locator-expanded limits, retaining their order.
    pub limits: [f64; 2],
    /// Built-in scale declaration.
    pub scale: BuiltinTransform,
    /// Shared minimum positive data coordinate.
    pub minimum_positive: f64,
    /// Margin in transformed coordinates.
    pub margin: f64,
    /// Nonpositive-data clipping policy of the forward transform.
    pub clip: bool,
    /// Selected sticky scalars. Host adapters retain their original scalar types.
    pub sticky: [Option<f64>; 2],
}

/// Inverse-transformed limits and ordered diagnostics before view-limit rounding.
#[derive(Clone, Copy, Debug)]
pub struct BodySolution {
    /// Final values after sticky replacement.
    pub limits: [f64; 2],
    /// Whether to publish the corresponding original sticky scalar.
    pub sticky_replaced: [bool; 2],
    /// Ordered margin arithmetic events, published at the existing host boundary.
    pub diagnostics: [OperationEvent; 8],
}

/// Common transform/margin/inverse kernel for autoscale and direct 3D setters.
/// The input pair and margin use the standard built-in f64 transport contract.
pub fn transformed_margin(
    scale: BuiltinTransform,
    limits: [f64; 2],
    margin: f64,
    clip: bool,
    skip_nonfinite: bool,
) -> Result<([f64; 2], super::stages::ScaledMargin), AxisError> {
    let transformed = [
        scale.forward_data(limits[0], clip)?,
        scale.forward_data(limits[1], clip)?,
    ];
    let expanded = scaled_margin_typed(transformed, margin, Precision::F64, Precision::F64, true);
    let result = if skip_nonfinite && !expanded.finite_delta {
        limits
    } else {
        [
            scale.inverse_data(expanded.limits[0])?,
            scale.inverse_data(expanded.limits[1])?,
        ]
    };
    Ok((result, expanded))
}

impl AutoscaleBody {
    /// Execute scale domain limiting, transformed margins and sticky replacement
    /// in one native call. Locator/user callbacks run outside this continuous step.
    pub fn solve(self) -> Result<BodySolution, AxisError> {
        let limited =
            self.scale
                .limit_range_typed(self.limits, self.minimum_positive, Precision::F64);
        let (limits, margin) =
            transformed_margin(self.scale, limited.limits, self.margin, self.clip, false)?;
        let sticky_replaced = sticky_choices(limits, self.sticky);
        Ok(BodySolution {
            limits: clamp_sticky(limits, self.sticky),
            sticky_replaced,
            diagnostics: margin.diagnostics,
        })
    }
}
