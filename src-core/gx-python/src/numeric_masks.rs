//! Native mask reduction for declared broadcast numeric stages.
use crate::numeric_array::{self, Scalar};
use matplotlib_gx_core::numeric::mask;
use numpy::{
    IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{exceptions::PyValueError, prelude::*};

/// Streaming domain validation; no element mask or transformed array is created.
#[pyfunction]
pub(crate) fn numeric_all_positive_finite(data: &Bound<'_, PyAny>) -> PyResult<bool> {
    let mut valid = true;
    numeric_array::visit(data, |value| {
        valid &= match value {
            Scalar::Integer(value) => value > 0,
            value => matplotlib_gx_core::numeric::float_storage::is_positive_finite_storage(
                value.arithmetic_float(),
            ),
        };
        Ok(())
    })?;
    Ok(valid)
}

/// Boolean-by-integer multiplication preserves integer storage without overflow.
#[pyfunction]
pub(crate) fn numeric_masked_integer<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    mask: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut values = Vec::new();
    let declaration = numeric_array::visit(data, |v| {
        values.push(v.integer()?);
        Ok(())
    })?;
    let mut selected = Vec::new();
    let mask_declaration = numeric_array::visit(mask, |v| {
        selected.push(v.integer()? != 0);
        Ok(())
    })?;
    if declaration.shape != mask_declaration.shape {
        return Err(PyValueError::new_err(
            "integer mask requires broadcast shape",
        ));
    }
    for (value, selected) in values.iter_mut().zip(selected) {
        if !selected {
            *value = 0;
        }
    }
    macro_rules! output {
        ($ty:ty) => {{
            let values: Vec<$ty> = values.into_iter().map(|v| v as $ty).collect();
            let result = ArrayD::from_shape_vec(IxDyn(&declaration.shape), values)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            Ok(result.into_pyarray(py).into_any())
        }};
    }
    match (declaration.kind, declaration.bytes) {
        ('i', 1) => output!(i8),
        ('i', 2) => output!(i16),
        ('i', 4) => output!(i32),
        ('i', 8) => output!(i64),
        ('u', 1) => output!(u8),
        ('u', 2) => output!(u16),
        ('u', 4) => output!(u32),
        ('u', 8) => output!(u64),
        ('b', 1) => {
            let values: Vec<bool> = values.into_iter().map(|v| v != 0).collect();
            let result = ArrayD::from_shape_vec(IxDyn(&declaration.shape), values)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            Ok(result.into_pyarray(py).into_any())
        }
        _ => Err(PyValueError::new_err(
            "integer mask requires integer storage",
        )),
    }
}

/// Combine broadcast masks and optionally the safe-division domain.
#[pyfunction]
pub(crate) fn numeric_mask<'py>(
    py: Python<'py>,
    inputs: Vec<Bound<'py, PyAny>>,
    domain: bool,
) -> PyResult<(Bound<'py, PyAny>, bool)> {
    if inputs.len() != 5 {
        return Err(PyValueError::new_err(
            "mask stage needs result, operands, and masks",
        ));
    }
    let mut shape = None;
    let mut arrays = Vec::new();
    for (index, input) in inputs.into_iter().enumerate() {
        let mut values = Vec::new();
        let declaration = numeric_array::visit(&input, |v| {
            values.push(v);
            Ok(())
        })?;
        if let Some(ref shape) = shape {
            if *shape != declaration.shape {
                return Err(PyValueError::new_err("mask inputs require broadcast shape"));
            }
        } else {
            shape = Some(declaration.shape);
        }
        let absolute = index == 1 || index == 2;
        let values: Vec<f64> = values
            .into_iter()
            .map(|value| {
                if absolute {
                    match value {
                        Scalar::Integer(v) => mask::integer_absolute(
                            v,
                            (declaration.bytes * 8) as u32,
                            declaration.kind == 'i',
                        ) as f64,
                        _ => value.arithmetic_float().abs(),
                    }
                } else {
                    value.arithmetic_float()
                }
            })
            .collect();
        arrays.push(values);
    }
    let mask: Vec<bool> = arrays[0]
        .iter()
        .enumerate()
        .map(|(i, value)| {
            arrays[3][i] != 0.
                || arrays[4][i] != 0.
                || (domain && mask::division_domain(*value, arrays[1][i], arrays[2][i]))
        })
        .collect();
    let any = mask.iter().any(|value| *value);
    let shape = shape.unwrap_or_default();
    let result = ArrayD::from_shape_vec(IxDyn(&shape), mask)
        .map_err(|e| PyValueError::new_err(e.to_string()))?;
    Ok((result.into_pyarray(py).into_any(), any))
}
