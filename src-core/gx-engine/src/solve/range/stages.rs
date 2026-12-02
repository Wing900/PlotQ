//! Reusable autoscale stages for shared summaries and explicit callback boundaries.

use crate::numeric::Precision;

/// Finite shared data endpoints, or None when an explicit empty view must remain.
pub fn shared_limits(intervals: &[[f64; 2]], explicit_view: bool) -> Option<[f64; 2]> {
    let mut finite = intervals
        .iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite());
    let Some(first) = finite.next() else {
        return (!explicit_view).then_some([f64::NEG_INFINITY, f64::INFINITY]);
    };
    let mut limits = [first; 2];
    for value in finite {
        if value < limits[0] {
            limits[0] = value;
        }
        if value > limits[1] {
            limits[1] = value;
        }
    }
    Some(limits)
}

/// Minimum data minpos with Python's stable ordering of explicit IEEE metadata.
pub fn shared_minimum(values: &[f64]) -> f64 {
    values
        .iter()
        .copied()
        .reduce(|current, next| if next < current { next } else { current })
        .unwrap_or(f64::INFINITY)
}

/// Nearest sticky boundaries. Sorting is unnecessary for this linear reduction.
pub fn sticky_bounds(limits: [f64; 2], values: &[f64], positive_only: bool) -> [Option<f64>; 2] {
    let tolerance = 1e-5 * (limits[1] - limits[0]).abs();
    let mut bounds = [None, None];
    for &value in values {
        if positive_only && value <= 0. {
            continue;
        }
        if value < limits[0] + tolerance && bounds[0].is_none_or(|old| value > old) {
            bounds[0] = Some(value);
        }
        if value >= limits[1] - tolerance && bounds[1].is_none_or(|old| value < old) {
            bounds[1] = Some(value);
        }
    }
    bounds
}

/// Apply sticky bounds after inverse transformation, preserving explicit NaN outputs.
pub fn clamp_sticky(mut limits: [f64; 2], bounds: [Option<f64>; 2]) -> [f64; 2] {
    let choices = sticky_choices(limits, bounds);
    for index in 0..2 {
        if choices[index]
            && let Some(bound) = bounds[index]
        {
            limits[index] = bound;
        }
    }
    limits
}

/// Identify which sticky scalars replace the original inverse-transform endpoints.
/// Hosts can preserve the original scalar dtype when no replacement occurs.
pub fn sticky_choices(limits: [f64; 2], bounds: [Option<f64>; 2]) -> [bool; 2] {
    [
        bounds[0].is_some_and(|v| v > limits[0]),
        bounds[1].is_some_and(|v| v < limits[1]),
    ]
}

/// Expand a transformed pair; nonfinite margins have the standard zero-delta effect.
pub fn scaled_margin(limits: [f64; 2], margin: f64) -> [f64; 2] {
    scaled_margin_typed(limits, margin, Precision::F64, Precision::F64, true).limits
}

/// Expanded transformed values and observable dtype/finite-delta metadata.
#[derive(Clone, Copy, Debug)]
pub struct ScaledMargin {
    /// Expanded endpoints in scale coordinates.
    pub limits: [f64; 2],
    /// Arithmetic precision of the endpoints passed to an inverse callback.
    pub precision: Precision,
    /// Whether the original delta was finite, before zero-delta substitution.
    pub finite_delta: bool,
}

/// Expand with explicit floating promotion and optional nonfinite-delta substitution.
/// Autoscale substitutes zero; the direct affine 3D setter preserves IEEE results.
pub fn scaled_margin_typed(
    limits: [f64; 2],
    margin: f64,
    input: Precision,
    arithmetic: Precision,
    zero_nonfinite: bool,
) -> ScaledMargin {
    let difference = input.round(limits[1] - limits[0]);
    scaled_margin_difference(
        limits,
        difference,
        margin,
        input,
        arithmetic,
        zero_nonfinite,
    )
}

/// Expand after an already-rounded subtraction, including integer transform results.
pub fn scaled_margin_difference(
    limits: [f64; 2],
    difference: f64,
    margin: f64,
    input: Precision,
    arithmetic: Precision,
    zero_nonfinite: bool,
) -> ScaledMargin {
    let delta = arithmetic.round(arithmetic.round(difference) * arithmetic.round(margin));
    let finite_delta = delta.is_finite();
    let (delta, precision) = if finite_delta || !zero_nonfinite {
        (delta, arithmetic)
    } else {
        (0., input)
    };
    ScaledMargin {
        limits: [
            precision.round(precision.round(limits[0]) - delta),
            precision.round(precision.round(limits[1]) + delta),
        ],
        precision,
        finite_delta,
    }
}
