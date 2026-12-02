//! Synchronous circular clipping over the same staged masked kernels used by host callbacks.
use super::coordinates::Coordinate;
use crate::{
    color::{
        masked::stages::{self, Kind, Value},
        typed::{Scalar, TypedError},
    },
    numeric::diagnostics::BinaryOperation,
};

fn declared(value: &Coordinate) -> Value {
    Value {
        data: value.data.clone(),
        mask: value.mask.clone(),
        explicit_mask: value.mask.iter().any(|v| *v),
        kind: Kind::Masked,
    }
}
fn binary(left: &Value, right: &Value, operation: BinaryOperation) -> Result<Value, TypedError> {
    let mut result = stages::binary(left, right, operation)?.value;
    stages::restore_binary(&mut result, left, right)?;
    Ok(result)
}
fn square(value: &Value) -> Result<Value, TypedError> {
    let mut result = stages::square(value)?.value;
    stages::finish_square(&mut result, value)?;
    Ok(result)
}
/// Clip already declared arrays without a host floating-policy publisher.
/// Interactive callers use the individual stages to interleave callbacks and live declarations.
pub fn clip(
    first: &mut Coordinate,
    second: &mut Coordinate,
    ignore: bool,
) -> Result<(), TypedError> {
    let half = Value::scalar(0.5);
    let x = square(&binary(&declared(first), &half, BinaryOperation::Subtract)?)?;
    let y = square(&binary(
        &declared(second),
        &half,
        BinaryOperation::Subtract,
    )?)?;
    let radius = binary(&x, &y, BinaryOperation::Add)?;
    if radius.kind == Kind::Constant {
        return Err(TypedError::Shape);
    }
    let outside = radius
        .data
        .values
        .iter()
        .map(|v| v.float() > 0.25)
        .collect::<Vec<_>>();
    if ignore {
        for axis in [first, second] {
            if axis.data.values.len() != outside.len() {
                return Err(TypedError::Shape);
            }
            for (value, outside) in axis.data.values.iter_mut().zip(&outside) {
                if *outside {
                    *value = axis.data.storage.cast(Scalar::Integer(-1));
                }
            }
        }
        return Ok(());
    }
    let selected = stages::selected(&radius, &outside)?;
    let mut root = stages::sqrt(&selected)?.value;
    stages::finish_sqrt(&mut root, &selected)?;
    let extent = binary(&Value::scalar(2.), &root, BinaryOperation::Multiply)?;
    for axis in [first, second] {
        let selected = stages::selected(&declared(axis), &outside)?;
        let centered = binary(&selected, &half, BinaryOperation::Subtract)?;
        let mut division = stages::binary(&centered, &extent, BinaryOperation::Divide)?.value;
        stages::divide_domain(&mut division, &centered, &extent)?;
        let product = stages::divide_restore_product(&division, &centered)?.value;
        stages::divide_restore_add(&mut division, &product)?;
        let projected = binary(&division, &half, BinaryOperation::Add)?;
        let mut index = 0;
        for (row, selected) in outside.iter().enumerate() {
            if *selected {
                axis.data.values[row] = axis.data.storage.cast(projected.data.values[index]);
                axis.mask[row] = projected.mask[index];
                index += 1;
            }
        }
    }
    Ok(())
}
