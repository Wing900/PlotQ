//! Boolean-index scalar assignment over shared typed ndarray transport.
use crate::{numeric_array, numeric_storage};
use matplotlib_gx_core::numeric::{
    Precision,
    diagnostics::{self, ErrorFlags},
    typed::{Buffer, Scalar, Storage},
};
use numpy::{
    Complex32, Complex64, IntoPyArray, PyReadwriteArrayDyn,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{
    exceptions::{PyIndexError, PyValueError},
    prelude::*,
    types::PyDict,
};

/// Assign a Python integer after validating the original boolean-index shape.
#[pyfunction]
#[pyo3(signature = (target, index, value, exclude=None, restore=None))]
pub(crate) fn numeric_assign_integer(
    py: Python<'_>,
    target: &Bound<'_, PyAny>,
    index: &Bound<'_, PyAny>,
    value: &Bound<'_, PyAny>,
    exclude: Option<&Bound<'_, PyAny>>,
    restore: Option<&Bound<'_, PyAny>>,
) -> PyResult<(&'static str, u8, u8)> {
    if !target
        .getattr("flags")?
        .getattr("writeable")?
        .extract::<bool>()?
    {
        return Err(PyValueError::new_err("assignment destination is read-only"));
    }
    let shape = target.getattr("shape")?.extract::<Vec<usize>>()?;
    let mut selected = Vec::new();
    let declaration = numeric_array::visit(index, |v| {
        selected.push(v.integer()? != 0);
        Ok(())
    })?;
    if let Some(exclude) = exclude {
        let mut excluded = Vec::new();
        let other = numeric_array::visit(exclude, |v| {
            excluded.push(v.integer()? != 0);
            Ok(())
        })?;
        if other.shape != declaration.shape {
            return Err(PyValueError::new_err(
                "assignment exclusion requires broadcast shapes",
            ));
        }
        if let Some(restore) = restore {
            let mut preserved = Vec::new();
            let restored = numeric_array::visit(restore, |v| {
                preserved.push(v.integer()? != 0);
                Ok(())
            })?;
            if restored.shape != declaration.shape {
                return Err(PyValueError::new_err(
                    "assignment restore requires broadcast shapes",
                ));
            }
            for (excluded, preserved) in excluded.iter_mut().zip(preserved) {
                *excluded &= !preserved;
            }
        }
        for (selected, excluded) in selected.iter_mut().zip(excluded) {
            *selected &= !excluded;
        }
    }
    if declaration.shape.len() > shape.len() {
        return Err(PyIndexError::new_err(format!(
            "too many indices for array: array is {}-dimensional, but {} were indexed",
            shape.len(),
            declaration.shape.len()
        )));
    }
    for (axis, (actual, expected)) in declaration.shape.iter().zip(&shape).enumerate() {
        if *actual != 0 && actual != expected {
            return Err(PyIndexError::new_err(format!(
                "boolean index did not match indexed array along axis {axis}; size of axis is {expected} but size of corresponding boolean axis is {actual}"
            )));
        }
    }
    let tail: usize = shape[declaration.shape.len()..].iter().product();
    selected = selected
        .into_iter()
        .flat_map(|v| std::iter::repeat_n(v, tail))
        .collect();
    if selected.is_empty() {
        selected.resize(shape.iter().product(), false);
    }
    let dtype = target.getattr("dtype")?;
    let kind = dtype.getattr("kind")?.extract::<String>()?;
    if kind == "c" {
        let precision = if dtype.getattr("itemsize")?.extract::<usize>()? == 8 {
            Precision::F32
        } else {
            Precision::F64
        };
        let converted = diagnostics::cast_float(value.extract::<f64>()?, precision);
        macro_rules! assign_complex {
            ($ty:ty, $entry:expr) => {{
                let entry: $ty = $entry;
                if target
                    .getattr("dtype")?
                    .getattr("isnative")?
                    .extract::<bool>()?
                    && target
                        .getattr("flags")?
                        .getattr("aligned")?
                        .extract::<bool>()?
                    && let Ok(mut array) = target.extract::<PyReadwriteArrayDyn<'_, $ty>>()
                {
                    for (slot, selected) in array.as_array_mut().iter_mut().zip(&selected) {
                        if *selected {
                            *slot = entry;
                        }
                    }
                } else {
                    let source = ArrayD::from_shape_vec(IxDyn(&shape), vec![entry; selected.len()])
                        .map_err(|e| PyValueError::new_err(e.to_string()))?;
                    let mask = ArrayD::from_shape_vec(IxDyn(&shape), selected)
                        .map_err(|e| PyValueError::new_err(e.to_string()))?;
                    let kwargs = PyDict::new(py);
                    kwargs.set_item("where", mask.into_pyarray(py))?;
                    // Identical dtype copy handles byte-swapped/unaligned storage.
                    py.import("numpy")?
                        .getattr("copyto")?
                        .call((target, source.into_pyarray(py)), Some(&kwargs))?;
                }
            }};
        }
        match precision {
            Precision::F32 => {
                assign_complex!(Complex32, Complex32::new(converted.value as f32, 0.))
            }
            _ => assign_complex!(Complex64, Complex64::new(converted.value, 0.)),
        }
        return Ok(("cast", converted.flags.bits(), 0));
    }
    let storage = numeric_storage::storage(target)?;
    let (entry, flags) = match storage {
        Storage::Bool => (
            Scalar::Integer(i128::from(value.is_truthy()?)),
            ErrorFlags::NONE,
        ),
        Storage::Float(precision) => {
            let result = diagnostics::cast_float(value.extract::<f64>()?, precision);
            (Scalar::Float(result.value), result.flags)
        }
        storage => (
            numeric_storage::weak(value, storage)?.values[0],
            ErrorFlags::NONE,
        ),
    };
    let output = Buffer {
        storage,
        shape,
        values: vec![entry; selected.len()],
    };
    numeric_storage::write_selected(py, target, &output, Some(&selected))?;
    Ok(("cast", flags.bits(), 0))
}
