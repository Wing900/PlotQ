//! Segmented LUT declarations and indexing around shared typed arithmetic stages.
use crate::{
    color::{
        array::operations,
        typed::{Buffer, Scalar, Storage, TypedError},
    },
    numeric::{
        Precision,
        diagnostics::{ErrorFlags, OperationEvent},
    },
};

/// Source validation and ndarray indexing failures.
#[derive(Debug)]
pub enum Error {
    /// Typed shape/allocation validation.
    Typed(TypedError),
    /// Channel x endpoints must cover the unit interval.
    Endpoints,
    /// A source element index is outside its current column.
    Index {
        /// Attempted index.
        index: i128,
        /// Column size.
        size: usize,
    },
}
impl From<TypedError> for Error {
    fn from(value: TypedError) -> Self {
        Self::Typed(value)
    }
}

/// Native linspace declaration at the fixed finite LUT endpoints.
pub fn positions(count: usize) -> Result<Buffer, TypedError> {
    let samples =
        crate::numeric::linspace::linspace_f64(0., 1., count).map_err(|_| TypedError::Capacity)?;
    debug_assert!(samples.diagnostics.is_empty());
    Ok(Buffer {
        storage: Storage::Float(Precision::F64),
        shape: vec![count],
        values: samples.values.into_iter().map(Scalar::Float).collect(),
    })
}
/// Validate x endpoints at the point where the upstream scalar indexing occurs.
pub fn endpoints(x: &Buffer) -> Result<(), Error> {
    let first = x.values.first().ok_or(Error::Index { index: 0, size: 0 })?;
    let last = x.values.last().ok_or(Error::Index { index: -1, size: 0 })?;
    if first.float() != 0. || last.float() != 1. {
        Err(Error::Endpoints)
    } else {
        Ok(())
    }
}
/// Adjacent differences used by the monotonicity validation, including bool XOR.
pub fn differences(x: &Buffer) -> Result<operations::Evaluated, TypedError> {
    let end = x.values.len().saturating_sub(1);
    let left = operations::slice(x, 1.min(x.values.len()), x.values.len())?;
    let right = operations::slice(x, 0, end)?;
    if x.storage == Storage::Bool {
        let values = left
            .values
            .iter()
            .zip(&right.values)
            .map(|(a, b)| Scalar::Integer(i128::from(a.integer() != b.integer())))
            .collect();
        return Ok(operations::Evaluated {
            values: Buffer {
                storage: Storage::Bool,
                shape: vec![end],
                values,
            },
            event: OperationEvent {
                operation: "not_equal",
                flags: ErrorFlags::NONE,
                ignored_flags: ErrorFlags::NONE,
            },
        });
    }
    operations::binary(
        &left,
        &right,
        crate::numeric::diagnostics::BinaryOperation::Subtract,
    )
}
/// Search sorted coordinates with NumPy's real/NaN ordering, retaining all query indices.
pub fn searchsorted(x: &Buffer, queries: &Buffer) -> Result<Vec<usize>, TypedError> {
    if x.shape.len() != 1 {
        return Err(TypedError::Shape);
    }
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(queries.values.len())
        .map_err(|_| TypedError::Capacity)?;
    for query in &queries.values {
        let query = query.float();
        let (mut low, mut high) = (0, x.values.len());
        while low < high {
            let middle = low + (high - low) / 2;
            let value = x.values[middle].float();
            if value < query || (query.is_nan() && !value.is_nan()) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        indices.push(low);
    }
    Ok(indices)
}
/// Gather one-dimensional columns at a captured search index, allowing negative wrapping.
pub fn take(values: &Buffer, indices: &[usize], offset: i128) -> Result<Buffer, Error> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(indices.len())
        .map_err(|_| TypedError::Capacity)?;
    let size = values.values.len();
    for index in indices {
        let index = *index as i128 + offset;
        let normalized = if index < 0 {
            index + size as i128
        } else {
            index
        };
        if normalized < 0 || normalized >= size as i128 {
            return Err(Error::Index { index, size });
        }
        output.push(values.values[normalized as usize]);
    }
    Ok(Buffer {
        storage: values.storage,
        shape: vec![indices.len()],
        values: output,
    })
}
