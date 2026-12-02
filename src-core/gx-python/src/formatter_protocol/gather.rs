//! Native boolean selection transport, preserving dtype bytes and object references.
use matplotlib_gx_core::solve::axis::formatter_predicate::selection::{Error, Selection};
use numpy::{IntoPyArray, PyReadonlyArrayDyn};
use pyo3::{
    exceptions::{PyIndexError, PyMemoryError, PyValueError},
    prelude::*,
    types::{PyBytes, PyBytesMethods},
};

pub(super) fn error(error: Error) -> PyErr {
    fn shape(values: &[usize]) -> String {
        let mut result = values
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        if values.len() == 1 {
            result.push(',');
        }
        format!("({result})")
    }
    match error {
        Error::Broadcast(left, right) => PyValueError::new_err(format!(
            "operands could not be broadcast together with shapes {} {} ",
            shape(&left),
            shape(&right)
        )),
        Error::TooMany { source, mask } => PyIndexError::new_err(format!(
            "too many indices for array: array is {source}-dimensional, but {mask} were indexed"
        )),
        Error::Dimension { axis, source, mask } => PyIndexError::new_err(format!(
            "boolean index did not match indexed array along axis {axis}; size of axis is {source} but size of corresponding boolean axis is {mask}"
        )),
        Error::Declaration => PyValueError::new_err("invalid boolean selection declaration"),
        Error::Allocation => PyMemoryError::new_err("boolean selection allocation failed"),
    }
}

pub(super) fn selected<'py>(
    source: &Bound<'py, PyAny>,
    selection: Selection,
) -> PyResult<Bound<'py, PyAny>> {
    let py = source.py();
    let dtype = source.getattr("dtype")?;
    let kind: char = dtype.getattr("kind")?.extract()?;
    let result = if kind == 'O' {
        let source: PyReadonlyArrayDyn<'_, Py<PyAny>> = source.extract()?;
        let values: Vec<_> = source.as_array().iter().map(|v| v.clone_ref(py)).collect();
        let selected: Vec<_> = selection
            .indices
            .iter()
            .map(|&i| {
                values
                    .get(i)
                    .map(|v| v.clone_ref(py))
                    .ok_or_else(|| PyValueError::new_err("boolean gather source changed"))
            })
            .collect::<PyResult<_>>()?;
        selected.into_pyarray(py).into_any()
    } else {
        let width: usize = dtype.getattr("itemsize")?.extract()?;
        let storage = crate::numeric_array::serialized_storage(source)?;
        let storage = storage.cast::<PyBytes>()?.as_bytes();
        let mut selected = Vec::new();
        selected
            .try_reserve(
                selection
                    .indices
                    .len()
                    .checked_mul(width)
                    .ok_or_else(|| PyValueError::new_err("boolean selection size overflow"))?,
            )
            .map_err(|_| PyMemoryError::new_err("boolean selection allocation failed"))?;
        for index in selection.indices {
            let start = index
                .checked_mul(width)
                .ok_or_else(|| PyValueError::new_err("boolean selection size overflow"))?;
            let end = start
                .checked_add(width)
                .ok_or_else(|| PyValueError::new_err("boolean selection size overflow"))?;
            selected.extend_from_slice(
                storage
                    .get(start..end)
                    .ok_or_else(|| PyValueError::new_err("boolean gather source changed"))?,
            );
        }
        py.import("numpy")?
            .call_method1("frombuffer", (PyBytes::new(py, &selected), dtype))?
            .call_method0("copy")?
    };
    result.call_method1("reshape", (selection.shape,))
}
