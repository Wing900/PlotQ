//! Scientific exponent selection with a late owner-policy publication boundary.
use super::formatter_stages::{Stage, StageError};
use crate::numeric::{
    Precision,
    diagnostics::{BinaryOperation, ErrorFlags, OperationEvent, binary},
};
use crate::solve::range::margin_integer::IntegerPrecision;

/// Visible-location reduction, independent of mutable offset and power limits.
#[derive(Clone, Copy, Debug)]
pub struct Visible {
    /// Largest absolute value, or None when all locations lie outside the view.
    pub maximum: Option<f64>,
    /// Source sorted view, retained across the owner's offset read.
    pub view: [f64; 2],
}

fn sorted(mut view: [f64; 2]) -> [f64; 2] {
    if view[1] < view[0] {
        view.swap(0, 1);
    }
    view
}

/// Reduce visible floating locations without changing their storage precision.
pub fn visible(locations: &[f64], view: [f64; 2]) -> Visible {
    let view = sorted(view);
    let maximum = locations
        .iter()
        .copied()
        .filter(|v| view[0] <= *v && *v <= view[1])
        .map(f64::abs)
        .reduce(f64::max);
    Visible { maximum, view }
}

/// Integer abs preserves the source signed-minimum wrap before reduction.
pub fn visible_integer(locations: &[i128], view: [f64; 2], precision: IntegerPrecision) -> Visible {
    let view = sorted(view);
    let maximum = locations
        .iter()
        .copied()
        .filter(|v| view[0] <= *v as f64 && *v as f64 <= view[1])
        .map(|v| precision.wrap(precision.wrap(v).abs()))
        .max()
        .map(|v| v as f64);
    Visible { maximum, view }
}

/// Floating reduction after the host has completed staged visibility predicates.
pub fn selected(locations: &[f64], view: [f64; 2]) -> Visible {
    Visible {
        maximum: locations.iter().copied().map(f64::abs).reduce(f64::max),
        view,
    }
}

/// Typed integer reduction after staged predicates, without a second comparison.
pub fn selected_integer(
    locations: &[i128],
    view: [f64; 2],
    precision: IntegerPrecision,
) -> Visible {
    Visible {
        maximum: locations
            .iter()
            .map(|&v| precision.wrap(precision.wrap(v).abs()))
            .max()
            .map(|v| v as f64),
        view,
    }
}

/// Compute the unbounded decimal exponent before rereading owner power limits.
pub fn magnitude(
    visible: Visible,
    has_offset: bool,
    numpy_view: bool,
    view_precision: Precision,
) -> Stage<i32> {
    let Some(maximum) = visible.maximum else {
        return Stage {
            result: Ok(0),
            diagnostics: Vec::new(),
        };
    };
    let mut diagnostics = Vec::new();
    let value = if has_offset {
        let span = binary(
            BinaryOperation::Subtract,
            view_precision,
            visible.view[1],
            visible.view[0],
        );
        if numpy_view && span.flags != ErrorFlags::NONE {
            diagnostics.push(OperationEvent {
                operation: "scalar subtract",
                flags: span.flags,
                ignored_flags: ErrorFlags::NONE,
            });
        }
        span.value
    } else {
        maximum
    };
    let result = if !has_offset && value == 0.0 {
        Ok(0)
    } else if value <= 0.0 {
        Err(StageError::MathDomain)
    } else if value.is_nan() {
        Err(StageError::NanInteger)
    } else if value.is_infinite() {
        Err(StageError::InfiniteInteger)
    } else {
        Ok(value.log10().floor() as i32)
    };
    Stage {
        result,
        diagnostics,
    }
}
