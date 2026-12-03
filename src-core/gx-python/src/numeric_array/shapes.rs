//! Source-compatible ndarray shape diagnostics shared by typed and object owners.
use pyo3::{exceptions::PyValueError, prelude::*};

fn shape(values: &[usize]) -> String {
    let mut text = values
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    if values.len() == 1 {
        text.push(',');
    }
    format!("({text})")
}
pub(crate) fn broadcast_error(left: &[usize], right: &[usize]) -> PyErr {
    PyValueError::new_err(format!(
        "operands could not be broadcast together with shapes {} {} ",
        shape(left),
        shape(right)
    ))
}
pub(crate) fn concatenate_ranks(shapes: &[&[usize]]) -> PyResult<()> {
    let Some(first) = shapes.first() else {
        return Err(PyValueError::new_err(
            "need at least one array to concatenate",
        ));
    };
    if first.is_empty() {
        return Err(PyValueError::new_err(
            "zero-dimensional arrays cannot be concatenated",
        ));
    }
    for (index, next) in shapes.iter().enumerate().skip(1) {
        if next.len() != first.len() {
            return Err(PyValueError::new_err(format!(
                "all the input arrays must have same number of dimensions, but the array at index 0 has {} dimension(s) and the array at index {index} has {} dimension(s)",
                first.len(),
                next.len()
            )));
        }
    }
    Ok(())
}
