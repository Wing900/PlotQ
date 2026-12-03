//! Staged simple-polygon stroke preparation with explicit diagnostic boundaries.
use crate::numeric::{
    Precision,
    diagnostics::{self, BinaryOperation, ErrorFlags},
    float_storage,
};
use matplotlib_gx_numeric_runtime::{RuntimeError, scoped_kernel};

/// Adjacent difference selection. Return before a host publishes subtraction
/// diagnostics: the host may mutate source vertices before the later gather.
pub fn changes(
    mut points: impl ExactSizeIterator<Item = [f64; 2]>,
) -> Result<(Vec<bool>, ErrorFlags), RuntimeError> {
    scoped_kernel::run(|| {
        let mut flags = ErrorFlags::NONE;
        let mut selected = Vec::with_capacity(points.len());
        let Some(mut previous) = points.next() else {
            return (selected, flags);
        };
        selected.push(true);
        for point in points {
            let mut changed = false;
            for (&right, &left) in point.iter().zip(&previous) {
                let result =
                    diagnostics::binary(BinaryOperation::Subtract, Precision::F64, right, left);
                flags = flags.union(result.flags);
                changed |= result.value != 0.;
            }
            selected.push(changed);
            previous = point;
        }
        (selected, flags)
    })
    .map(|result| result.0)
}

/// Gather using an already computed mask, then omit a duplicate closing point.
/// None reports a changed source length at the diagnostic callback boundary.
pub fn ring(
    points: impl ExactSizeIterator<Item = [f64; 2]>,
    selected: &[bool],
) -> Result<Option<Vec<[f64; 2]>>, RuntimeError> {
    scoped_kernel::run(|| {
        if points.len() != selected.len() {
            return None;
        }
        let mut ring: Vec<_> = points
            .zip(selected)
            .filter_map(|(p, keep)| keep.then_some(p))
            .collect();
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        Some(ring)
    })
    .map(|result| result.0)
}

/// One independent midpoint operation, preserving multiply/add publication.
pub fn arithmetic(
    left: [f64; 2],
    right: [f64; 2],
    operation: BinaryOperation,
) -> Result<([f64; 2], ErrorFlags), RuntimeError> {
    scoped_kernel::run(|| {
        let mut flags = ErrorFlags::NONE;
        let result = std::array::from_fn(|i| {
            let result = diagnostics::binary(operation, Precision::F64, left[i], right[i]);
            flags = flags.union(result.flags);
            float_storage::propagate_nan(result.value, &[right[i], left[i]])
        });
        (result, flags)
    })
    .map(|result| result.0)
}

/// Start/end the open stroke at a midpoint inside its first polygon edge.
pub fn seam(
    mut ring: impl ExactSizeIterator<Item = [f64; 2]>,
    midpoint: [f64; 2],
) -> Vec<[f64; 2]> {
    let mut result = Vec::with_capacity(ring.len() + 2);
    result.push(midpoint);
    let first = ring.next();
    result.extend(ring);
    result.extend(first);
    result.push(midpoint);
    result
}
