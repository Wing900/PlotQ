//! Transport for independent polygon stages; Python owns notification ordering.
use crate::numeric_array;
use matplotlib_gx_core::{geometry::path_outline as core, numeric::diagnostics::BinaryOperation};
use numpy::{IntoPyArray, PyReadonlyArray2, PyUntypedArrayMethods, ndarray::Array2};
use pyo3::{
    exceptions::{PyIndexError, PyValueError},
    prelude::*,
};

type Event = (&'static str, u8, u8);
fn error(value: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(value.to_string())
}
fn with_points<R>(
    source: &Bound<'_, PyAny>,
    apply: impl FnOnce(&mut dyn ExactSizeIterator<Item = [f64; 2]>) -> R,
) -> PyResult<R> {
    let array: PyReadonlyArray2<'_, f64> = source.extract()?;
    if array.shape()[1] != 2 {
        return Err(error("path vertices require shape (N,2)"));
    }
    if array.is_aligned() {
        let view = array.as_array();
        return Ok(apply(
            &mut view.rows().into_iter().map(|row| [row[0], row[1]]),
        ));
    }
    let mut values = Vec::new();
    numeric_array::visit(source, |value| {
        values.push(value.arithmetic_float());
        Ok(())
    })?;
    Ok(apply(&mut values.as_chunks::<2>().0.iter().copied()))
}
fn array(py: Python<'_>, points: Vec<[f64; 2]>) -> PyResult<Bound<'_, PyAny>> {
    Ok(
        Array2::from_shape_vec((points.len(), 2), points.into_flattened())
            .map_err(error)?
            .into_pyarray(py)
            .into_any(),
    )
}

#[pyfunction]
pub(crate) fn path_edge_changes<'py>(
    py: Python<'py>,
    source: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyAny>, Event)> {
    let (mask, flags) = with_points(source, |points| core::changes(points))?.map_err(error)?;
    Ok((
        mask.into_pyarray(py).into_any(),
        ("subtract", flags.bits(), 0),
    ))
}
#[pyfunction]
pub(crate) fn path_outline_ring<'py>(
    py: Python<'py>,
    source: &Bound<'py, PyAny>,
    selected: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let mut mask = Vec::new();
    numeric_array::visit(selected, |value| {
        mask.push(value.integer()? != 0);
        Ok(())
    })?;
    let (count, ring) = with_points(source, |points| (points.len(), core::ring(points, &mask)))?;
    let ring = ring.map_err(error)?.ok_or_else(|| PyIndexError::new_err(format!(
        "boolean index did not match indexed array along axis 0; size of axis is {} but size of corresponding boolean axis is {}", count, mask.len())))?;
    array(py, ring)
}
#[pyfunction]
pub(crate) fn path_midpoint_step<'py>(
    py: Python<'py>,
    left: [f64; 2],
    right: [f64; 2],
    add: bool,
) -> PyResult<(Bound<'py, PyAny>, Event)> {
    let (result, flags) = core::arithmetic(
        left,
        right,
        if add {
            BinaryOperation::Add
        } else {
            BinaryOperation::Multiply
        },
    )
    .map_err(error)?;
    Ok((
        result.to_vec().into_pyarray(py).into_any(),
        (if add { "add" } else { "multiply" }, flags.bits(), 0),
    ))
}
#[pyfunction]
pub(crate) fn path_outline_seam<'py>(
    py: Python<'py>,
    ring: &Bound<'py, PyAny>,
    midpoint: [f64; 2],
) -> PyResult<Bound<'py, PyAny>> {
    array(
        py,
        with_points(ring, |points| core::seam(points, midpoint))?,
    )
}
