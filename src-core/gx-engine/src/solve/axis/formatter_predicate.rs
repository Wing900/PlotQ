//! View-bound predicates split before scalar-conversion callbacks reread arrays.
//! Independent staging primitive; source activation waits for typed acceptance.
use super::formatter_stages::Stage;
use crate::numeric::{
    Precision,
    diagnostics::{ErrorFlags, OperationEvent, cast_float},
};

/// Converted bound retained across callback publication, never an array snapshot.
#[derive(Clone, Copy, Debug)]
pub struct FloatBound {
    value: f64,
}

/// Prepare the NumPy weak scalar before the array comparison loop begins.
/// Strong scalars have already selected a non-narrowing common dtype.
pub fn float_bound(value: f64, precision: Precision, weak: bool) -> Stage<FloatBound> {
    let converted = cast_float(value, precision);
    let diagnostics = if weak && converted.flags != ErrorFlags::NONE {
        vec![OperationEvent {
            operation: "cast",
            flags: converted.flags,
            ignored_flags: ErrorFlags::UNDERFLOW,
        }]
    } else {
        Vec::new()
    };
    Stage {
        result: Ok(FloatBound {
            value: converted.value,
        }),
        diagnostics,
    }
}

/// Compare the post-callback array with one bound. Quiet and signaling NaNs both
/// compare false without NumPy comparison diagnostics in the source loop.
pub fn compare_float(locations: &[f64], bound: FloatBound, lower: bool) -> Vec<bool> {
    locations
        .iter()
        .map(|&value| {
            if lower {
                bound.value <= value
            } else {
                value <= bound.value
            }
        })
        .collect()
}

/// Exact integer comparison for native-range integral declarations.
/// The caller handles arbitrary-size Python integers through a sign/range
/// declaration before narrowing; comparison never wraps a weak scalar bound.
pub fn compare_integer(locations: &[i128], bound: i128, lower: bool) -> Vec<bool> {
    locations
        .iter()
        .map(|&value| {
            if lower {
                bound <= value
            } else {
                value <= bound
            }
        })
        .collect()
}

/// Changed mask lengths are deferred to the host's source broadcast error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaskShape {
    /// First comparison output length.
    pub left: usize,
    /// Second comparison output length.
    pub right: usize,
}

/// Combine the two source masks and return original storage indices.
pub fn selected(left: &[bool], right: &[bool]) -> Result<Vec<usize>, MaskShape> {
    if left.len() != right.len() && left.len() != 1 && right.len() != 1 {
        return Err(MaskShape {
            left: left.len(),
            right: right.len(),
        });
    }
    let count = if left.len() == 1 {
        right.len()
    } else {
        left.len()
    };
    Ok((0..count)
        .filter(|&index| {
            left[if left.len() == 1 { 0 } else { index }]
                && right[if right.len() == 1 { 0 } else { index }]
        })
        .collect())
}
#[path = "formatter_predicate/selection.rs"]
pub mod selection;
