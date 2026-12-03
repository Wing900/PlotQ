//! Segmented lookup stages retaining real or complex component declarations.
use super::stages;
use crate::{
    color::{
        array::values::{self, Array, Evaluated},
        typed::{Buffer, Scalar, TypedError},
    },
    numeric::{complex, diagnostics::BinaryOperation},
};

/// Typed source failure, preserving the existing real indexing metadata.
#[derive(Debug)]
pub enum Error {
    /// Coordinate validation or indexed gather failure.
    Source(stages::Error),
    /// Array arithmetic or native environment failure.
    Arithmetic(values::Error),
}
impl From<TypedError> for Error {
    fn from(value: TypedError) -> Self {
        Self::Arithmetic(value.into())
    }
}
impl From<values::Error> for Error {
    fn from(value: values::Error) -> Self {
        Self::Arithmetic(value)
    }
}
impl From<stages::Error> for Error {
    fn from(value: stages::Error) -> Self {
        Self::Source(value)
    }
}

/// Validate both complex components of the source endpoints.
pub fn endpoints(x: &Array) -> Result<(), Error> {
    if !x.is_complex() {
        return stages::endpoints(x.real()).map_err(Into::into);
    }
    if x.real().values.is_empty() {
        return Err(stages::Error::Index { index: 0, size: 0 }.into());
    }
    let first = x.value(0);
    let last = x.value(x.real().values.len() - 1);
    if first.real != 0. || first.imaginary != 0. || last.real != 1. || last.imaginary != 0. {
        Err(stages::Error::Endpoints.into())
    } else {
        Ok(())
    }
}

/// Adjacent differences preserve the original real/bool kernel and complex dtype.
pub fn differences(x: &Array) -> Result<Evaluated, Error> {
    if !x.is_complex() {
        return Ok(stages::differences(x.real())?.into());
    }
    let length = x.real().values.len();
    let left = x.slice(1.min(length), length)?;
    let right = x.slice(0, length.saturating_sub(1))?;
    Ok(values::binary(&left, &right, BinaryOperation::Subtract)?)
}

/// Search in the complex total ordering; real declarations reuse the real source stage.
pub fn searchsorted(x: &Array, query: &Array) -> Result<Vec<usize>, Error> {
    if !x.is_complex() && !query.is_complex() {
        return Ok(stages::searchsorted(x.real(), query.real())?);
    }
    if x.real().shape.len() != 1 {
        return Err(TypedError::Shape.into());
    }
    let mut result = Vec::new();
    result
        .try_reserve_exact(query.real().values.len())
        .map_err(|_| TypedError::Capacity)?;
    for index in 0..query.real().values.len() {
        let query = query.value(index);
        let (mut low, mut high) = (0, x.real().values.len());
        while low < high {
            let middle = low + (high - low) / 2;
            if complex::sort_less(x.value(middle), query) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        result.push(low);
    }
    Ok(result)
}

/// Gather both components using the same checked real indexing contract.
pub fn take(source: &Array, indices: &[usize], offset: i128) -> Result<Array, Error> {
    let real = stages::take(source.real(), indices, offset)?;
    let Some(imaginary) = source.imaginary() else {
        return Ok(real.into());
    };
    let imaginary = Buffer {
        storage: source.real().storage,
        shape: source.real().shape.clone(),
        values: imaginary.iter().map(|v| Scalar::Float(*v)).collect(),
    };
    let imaginary = stages::take(&imaginary, indices, offset)?
        .values
        .iter()
        .map(|v| v.float())
        .collect();
    Ok(Array::complex(real, imaginary)?)
}
