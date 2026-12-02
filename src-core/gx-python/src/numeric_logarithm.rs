//! Typed source mask declarations for staged logarithmic transforms.
use crate::numeric_array;
use matplotlib_gx_core::numeric::logarithm_mask;
use numpy::{
    IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{exceptions::PyValueError, prelude::*};

/// Return domain-fill, clip-write and final mask for broadcast source storage.
#[pyfunction]
pub(crate) fn numeric_log_masks<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    mask: &Bound<'py, PyAny>,
    masked: bool,
    clip: bool,
    hard: bool,
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let mut source = Vec::new();
    let declaration = numeric_array::visit(data, |v| {
        source.push(v.arithmetic_float());
        Ok(())
    })?;
    let mut source_mask = Vec::new();
    let mask_declaration = numeric_array::visit(mask, |v| {
        source_mask.push(v.integer()? != 0);
        Ok(())
    })?;
    if declaration.shape != mask_declaration.shape {
        return Err(PyValueError::new_err("log masks require broadcast shape"));
    }
    let mut domain = Vec::new();
    let mut write = Vec::new();
    let mut result = Vec::new();
    for (value, mask) in source.into_iter().zip(source_mask) {
        let masks = logarithm_mask::element(value, mask, masked, clip, hard);
        domain.push(masks.domain);
        write.push(masks.clip_write);
        result.push(masks.result);
    }
    [domain, write, result]
        .into_iter()
        .map(|values| {
            let array = ArrayD::from_shape_vec(IxDyn(&declaration.shape), values)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            Ok(array.into_pyarray(py).into_any())
        })
        .collect()
}
