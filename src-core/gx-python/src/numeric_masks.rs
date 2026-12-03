//! Native mask reduction for declared broadcast numeric stages.
use crate::numeric_array::{self, Scalar};
use matplotlib_gx_core::numeric::{diagnostics, float_storage, mask};
use numpy::{
    IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{exceptions::PyValueError, prelude::*};

/// Streaming domain validation; no element mask or transformed array is created.
#[pyfunction]
pub(crate) fn numeric_all_positive_finite(data: &Bound<'_, PyAny>) -> PyResult<bool> {
    all_values(data, mask::Predicate::Positive, None).map(|result| result.0)
}

#[pyfunction]
#[pyo3(signature=(data, predicate, excluded=None))]
pub(crate) fn numeric_all_predicate(
    data: &Bound<'_, PyAny>,
    predicate: &str,
    excluded: Option<&Bound<'_, PyAny>>,
) -> PyResult<(bool, (&'static str, u8, u8))> {
    let predicate = match predicate {
        "finite" => mask::Predicate::Finite,
        "positive" => mask::Predicate::Positive,
        "nonnegative" => mask::Predicate::Nonnegative,
        "not_negative" => mask::Predicate::NotNegative,
        "unit" => mask::Predicate::Unit,
        "zero" => mask::Predicate::Zero,
        "truth" => mask::Predicate::Truth,
        _ => {
            return Err(PyValueError::new_err(
                "unknown numeric validation predicate",
            ));
        }
    };
    let (valid, flags) = all_values(data, predicate, excluded)?;
    let operation = if matches!(predicate, mask::Predicate::Truth) {
        "reduce"
    } else {
        "cast"
    };
    Ok((valid, (operation, flags, 0)))
}

fn all_values(
    data: &Bound<'_, PyAny>,
    predicate: mask::Predicate,
    excluded: Option<&Bound<'_, PyAny>>,
) -> PyResult<(bool, u8)> {
    let mut mask = Vec::new();
    if let Some(excluded) = excluded {
        numeric_array::visit(excluded, |value| {
            mask.push(value.integer()? != 0);
            Ok(())
        })?;
    }
    let mut valid = true;
    let mut finite = true;
    let mut flags = 0;
    let mut index = 0;
    let mut included = 0;
    numeric_array::visit(data, |value| {
        let skip = if excluded.is_none() {
            false
        } else if mask.len() == 1 {
            mask[0]
        } else {
            *mask
                .get(index)
                .ok_or_else(|| PyValueError::new_err("validation mask length mismatch"))?
        };
        index += 1;
        // MaskedArray._comparison converts the Python integer bound to an
        // int64 ndarray. Promotion therefore casts binary32 input to binary64,
        // including excluded storage, before applying the result mask.
        if excluded.is_some()
            && matches!(
                predicate,
                mask::Predicate::Positive
                    | mask::Predicate::Nonnegative
                    | mask::Predicate::NotNegative
                    | mask::Predicate::Unit
                    | mask::Predicate::Zero
            )
            && let Scalar::Single(value) = value
        {
            flags |= float_storage::cast_single(value).flags.bits();
        }
        if !skip {
            included += 1;
            // Binary16 truth uses storage classification; binary32/64 truth
            // conversion reports invalid for a signaling NaN.
            if matches!(predicate, mask::Predicate::Truth)
                && matches!(value, Scalar::Single(_) | Scalar::Double(_))
                && float_storage::is_signaling_nan_storage(value.arithmetic_float())
            {
                flags |= diagnostics::ErrorFlags::INVALID.bits();
            }
            if matches!(predicate, mask::Predicate::Unit) {
                finite &= mask::Predicate::Finite.float(value.arithmetic_float());
            }
            valid &= match value {
                Scalar::Integer(value) => predicate.integer(value),
                value => predicate.float(value.arithmetic_float()),
            };
        }
        Ok(())
    })?;
    if excluded.is_some() && mask.len() != 1 && mask.len() != index {
        return Err(PyValueError::new_err("validation mask length mismatch"));
    }
    // Boolean comparison expressions collapse an empty mask to nomask. The
    // finite ufunc produces an explicit empty mask even for a nomask input;
    // direct truth preserves nomask and its ordinary empty-array identity.
    let empty_identity = index == 0
        && ((mask == [false] && matches!(predicate, mask::Predicate::Truth))
            || matches!(
                predicate,
                mask::Predicate::Positive | mask::Predicate::Nonnegative
            ));
    let has_result = excluded.is_none() || included > 0 || empty_identity;
    // Unit validation short-circuits after its finite reduction. A masked-out
    // signaling value is cast only if that reduction accepts the other values.
    if matches!(predicate, mask::Predicate::Unit) && !(finite && has_result) {
        flags = 0;
    }
    let valid = valid
        && (has_result
            || matches!(
                predicate,
                mask::Predicate::Zero | mask::Predicate::NotNegative
            ));
    Ok((valid, flags))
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
