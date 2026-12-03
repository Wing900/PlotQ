//! Synchronous declaration facade over the same staged LUT arithmetic kernels.
use super::{Channel, stages};
use crate::{
    color::{
        ColorError,
        array::operations,
        typed::{Buffer, Scalar, Storage, TypedError},
    },
    numeric::{Precision, diagnostics::BinaryOperation},
};

fn typed(error: TypedError) -> ColorError {
    if matches!(error, TypedError::Capacity) {
        ColorError::Capacity
    } else {
        ColorError::LutShape
    }
}
fn source(error: stages::Error) -> ColorError {
    match error {
        stages::Error::Typed(e) => typed(e),
        _ => ColorError::LutShape,
    }
}
fn scalar(value: f64, precision: Precision) -> Buffer {
    Buffer {
        storage: Storage::Float(precision),
        shape: vec![],
        values: vec![Scalar::Float(precision.round(value))],
    }
}
fn binary(a: &Buffer, b: &Buffer, operation: BinaryOperation) -> Result<Buffer, ColorError> {
    Ok(operations::binary(a, b, operation).map_err(typed)?.values)
}
pub(super) fn positions(count: usize, gamma: f64) -> Result<Buffer, ColorError> {
    let input = stages::positions(count).map_err(typed)?;
    Ok(operations::power(&input, &scalar(gamma, Precision::F64))
        .map_err(typed)?
        .values)
}
pub(super) fn channel(count: usize, gamma: f64, channel: &Channel) -> Result<Vec<f64>, ColorError> {
    let mut result = match channel {
        Channel::Samples(samples) => {
            if samples.len() != count && samples.len() != 1 {
                return Err(ColorError::LutShape);
            }
            Buffer {
                storage: Storage::Float(Precision::F64),
                shape: vec![count],
                values: (0..count)
                    .map(|i| Scalar::Float(samples[if samples.len() == 1 { 0 } else { i }]))
                    .collect(),
            }
        }
        Channel::Segments { points, precision } => {
            if count == 0 {
                return Err(ColorError::LutShape);
            }
            let declared = Buffer {
                storage: Storage::Float(*precision),
                shape: vec![points.len(), 3],
                values: points
                    .iter()
                    .flatten()
                    .copied()
                    .map(Scalar::Float)
                    .collect(),
            };
            let x = operations::column(&declared, 0).map_err(typed)?;
            let y0 = operations::column(&declared, 1).map_err(typed)?;
            let y1 = operations::column(&declared, 2).map_err(typed)?;
            stages::endpoints(&x).map_err(source)?;
            if stages::differences(&x)
                .map_err(typed)?
                .values
                .values
                .iter()
                .any(|v| v.float() < 0.)
            {
                return Err(ColorError::LutShape);
            }
            if count == 1 {
                operations::slice(&y0, points.len() - 1, points.len()).map_err(typed)?
            } else {
                let extent = (count - 1) as f64;
                let x = binary(&x, &scalar(extent, *precision), BinaryOperation::Multiply)?;
                let positions = binary(
                    &scalar(extent, Precision::F64),
                    &positions(count, gamma)?,
                    BinaryOperation::Multiply,
                )?;
                let indices = stages::searchsorted(&x, &positions).map_err(typed)?;
                let indices = &indices[1..count - 1];
                let previous = stages::take(&x, indices, -1).map_err(source)?;
                let next = stages::take(&x, indices, 0).map_err(source)?;
                let numerator = binary(
                    &operations::slice(&positions, 1, count - 1).map_err(typed)?,
                    &previous,
                    BinaryOperation::Subtract,
                )?;
                let denominator = binary(&next, &previous, BinaryOperation::Subtract)?;
                let distance = binary(&numerator, &denominator, BinaryOperation::Divide)?;
                let low = stages::take(&y1, indices, -1).map_err(source)?;
                let high = stages::take(&y0, indices, 0).map_err(source)?;
                let delta = binary(&high, &low, BinaryOperation::Subtract)?;
                let middle = binary(
                    &binary(&distance, &delta, BinaryOperation::Multiply)?,
                    &low,
                    BinaryOperation::Add,
                )?;
                let mut first = operations::slice(&y1, 0, 1).map_err(typed)?;
                let mut middle = middle;
                let mut last =
                    operations::slice(&y0, points.len() - 1, points.len()).map_err(typed)?;
                for part in [&mut first, &mut middle, &mut last] {
                    operations::cast_double(part);
                }
                first.values.extend(middle.values);
                first.values.extend(last.values);
                first.shape = vec![count];
                first
            }
        }
    };
    operations::clip_float_bounds(&mut result);
    Ok(result.values.into_iter().map(Scalar::float).collect())
}
