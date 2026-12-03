//! Complex Logit spacing, promoted keys, and the shared partial-order sorter.
use super::logit_selection;
use crate::numeric::{
    Precision,
    complex::{self, MultiplyMode, Value},
    complex_log,
    diagnostics::{BinaryOperation, ErrorFlags, OperationEvent},
};
use matplotlib_gx_numeric_runtime::RuntimeError;

/// Source key tuple after concatenate promotes both components to binary64.
#[derive(Clone, Copy)]
pub struct Key {
    /// Source minimum of adjacent complex spacings.
    pub minimum: Value,
    /// Sum of adjacent spacings after binary64 promotion.
    pub total: Value,
}
/// Source spacing operation product and its ordered diagnostic publications.
pub struct Spacing {
    /// Tuple keys in original location order.
    pub keys: Vec<Key>,
    /// Array operation events before owner state is read again.
    pub diagnostics: Vec<OperationEvent>,
}
/// Source sort result and scalar-comparison events before the owner reads tail size.
pub struct Sorted {
    /// Stable source-order indices before the tail slice.
    pub indices: Vec<usize>,
    /// Scalar comparison events in the sorter's comparison sequence.
    pub diagnostics: Vec<OperationEvent>,
}

fn event(events: &mut Vec<OperationEvent>, operation: &'static str, flags: ErrorFlags) {
    if flags != ErrorFlags::NONE {
        events.push(OperationEvent {
            operation,
            flags,
            ignored_flags: ErrorFlags::NONE,
        });
    }
}
fn arithmetic(
    operation: BinaryOperation,
    precision: Precision,
    left: Value,
    right: Value,
) -> Result<complex::Outcome, RuntimeError> {
    complex::binary(operation, precision, left, right, MultiplyMode::Vector)
}

/// Compute only source numeric intermediates; no owner state or labels are read.
pub fn spacing(locations: &[Value], precision: Precision) -> Result<Spacing, RuntimeError> {
    matplotlib_gx_numeric_runtime::scoped_kernel::run(|| spacing_inner(locations, precision))?.0
}

fn spacing_inner(locations: &[Value], precision: Precision) -> Result<Spacing, RuntimeError> {
    let one = Value {
        real: 1.,
        imaginary: 0.,
    };
    let mut diagnostics = Vec::new();
    let mut flags = ErrorFlags::NONE;
    let mut values = Vec::with_capacity(locations.len());
    for &value in locations {
        let result = arithmetic(BinaryOperation::Divide, precision, one, value)?;
        flags = flags.union(result.flags);
        values.push(result.value);
    }
    event(&mut diagnostics, "divide", flags);
    flags = ErrorFlags::NONE;
    for value in &mut values {
        let result = arithmetic(BinaryOperation::Subtract, precision, *value, one)?;
        flags = flags.union(result.flags);
        *value = result.value;
    }
    event(&mut diagnostics, "subtract", flags);
    let result = complex_log::logarithm(precision, &values)?;
    event(&mut diagnostics, "log", result.flags);
    let values: Vec<_> = result
        .values
        .into_iter()
        .map(|v| Value {
            real: f64::from_bits(v.real.to_bits() ^ (1_u64 << 63)),
            imaginary: f64::from_bits(v.imaginary.to_bits() ^ (1_u64 << 63)),
        })
        .collect();
    flags = ErrorFlags::NONE;
    let mut differences = Vec::with_capacity(values.len().saturating_sub(1));
    for pair in values.windows(2) {
        let result = arithmetic(BinaryOperation::Subtract, precision, pair[1], pair[0])?;
        flags = flags.union(result.flags);
        differences.push(result.value);
    }
    event(&mut diagnostics, "subtract", flags);
    let infinity = Value {
        real: f64::INFINITY,
        imaginary: 0.,
    };
    let zero = Value {
        real: 0.,
        imaginary: 0.,
    };
    let mut minima = Vec::with_capacity(differences.len() + 1);
    for index in 0..=differences.len() {
        let left = index
            .checked_sub(1)
            .map(|i| differences[i])
            .unwrap_or(infinity);
        let right = differences.get(index).copied().unwrap_or(infinity);
        // Source complex minimum clears comparison flags after its loop.
        let retain = left.real.is_nan()
            || left.imaginary.is_nan()
            || complex::less(left, right).0
            || (left.real == right.real && left.imaginary == right.imaginary);
        minima.push(if retain { left } else { right });
    }
    flags = ErrorFlags::NONE;
    let mut keys = Vec::with_capacity(minima.len());
    for (index, minimum) in minima.into_iter().enumerate() {
        let left = index.checked_sub(1).map(|i| differences[i]).unwrap_or(zero);
        let right = differences.get(index).copied().unwrap_or(zero);
        let result = arithmetic(BinaryOperation::Add, Precision::F64, left, right)?;
        flags = flags.union(result.flags);
        keys.push(Key {
            minimum,
            total: result.value,
        });
    }
    event(&mut diagnostics, "add", flags);
    Ok(Spacing { keys, diagnostics })
}

/// Preserve tuple equality and scalar rich-comparison order.
///
/// NumPy complex scalar rich comparisons do not publish ufunc diagnostics.
/// Calling the array comparison publisher here would add invalid warnings for NaNs.
pub fn sorted(keys: &[Key], count: usize) -> Result<Sorted, SortError> {
    matplotlib_gx_numeric_runtime::scoped_kernel::run(|| sorted_inner(keys, count))
        .map_err(SortError::Environment)?
        .0
}

/// Source index failures remain distinct from environment protection failures.
#[derive(Debug)]
pub enum SortError {
    /// The current owner count exceeds the prepared keys.
    Index,
    /// The caller environment could not be saved or restored.
    Environment(RuntimeError),
}

fn sorted_inner(keys: &[Key], count: usize) -> Result<Sorted, SortError> {
    if count > keys.len() {
        return Err(SortError::Index);
    }
    let indices = logit_selection::sort_by(count, |a, b| {
        if a == b {
            return false;
        }
        for (left, right) in [
            (keys[a].minimum, keys[b].minimum),
            (keys[a].total, keys[b].total),
        ] {
            if left.real == right.real && left.imaginary == right.imaginary {
                continue;
            }
            // Scalar rich comparison is lexicographic without the array
            // ufunc's imaginary-NaN guard when the real components differ.
            return left.real < right.real
                || (left.real == right.real && left.imaginary < right.imaginary);
        }
        false
    });
    Ok(Sorted {
        indices,
        diagnostics: Vec::new(),
    })
}
