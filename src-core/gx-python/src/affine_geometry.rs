//! Float64 declaration transport for the standard affine point entrypoint.
pub(crate) mod rotation;
use crate::numeric_array;
use matplotlib_gx_core::geometry::affine::{self, Affine2};
use numpy::{
    IntoPyArray, PyReadonlyArrayDyn, PyUntypedArrayMethods,
    ndarray::{ArrayD, Ix1, Ix2, IxDyn},
};
use pyo3::{
    exceptions::{PyMemoryError, PyRuntimeError, PyValueError},
    prelude::*,
};

fn error(error: affine::Error) -> PyErr {
    match error {
        affine::Error::Allocation(error) => PyMemoryError::new_err(error.to_string()),
        affine::Error::Runtime(error) => {
            PyRuntimeError::new_err(format!("affine runtime: {error:?}"))
        }
    }
}

fn matrix(source: Option<&Bound<'_, PyAny>>) -> PyResult<Affine2> {
    let Some(source) = source else {
        return Ok(Affine2::IDENTITY);
    };
    let array: PyReadonlyArrayDyn<'_, f64> = source.extract()?;
    if array.shape() != [3, 3] {
        return Err(PyValueError::new_err(
            "Invalid affine transformation matrix",
        ));
    }
    // The shared reader handles unaligned declarations without forming an
    // unaligned float reference. The homogeneous bottom row is intentionally
    // ignored, as in the source affine converter.
    let mut rows = [0.; 9];
    let mut index = 0;
    numeric_array::visit(source, |value| {
        rows[index] = value.arithmetic_float();
        index += 1;
        Ok(())
    })?;
    Ok(Affine2 {
        x: [rows[0], rows[1], rows[2]],
        y: [rows[3], rows[4], rows[5]],
    })
}

#[pyfunction]
#[pyo3(signature=(points, trans=None))]
pub(crate) fn affine_transform<'py>(
    py: Python<'py>,
    points: &Bound<'py, PyAny>,
    trans: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let affine = matrix(trans)?;
    let array: PyReadonlyArrayDyn<'_, f64> = points.extract()?;
    let shape = array.shape();
    let output_shape = match shape {
        [2] => vec![2],
        [_] => return Err(PyRuntimeError::new_err("Invalid vertices array.")),
        [0, _] => vec![0, 2],
        [rows, 2] => vec![*rows, 2],
        [rows, columns] => {
            return Err(PyValueError::new_err(format!(
                "vertices must have shape (N, 2), got ({rows}, {columns})"
            )));
        }
        _ => {
            return Err(PyValueError::new_err(format!(
                "vertices must be 1D or 2D, not{}D",
                shape.len()
            )));
        }
    };
    let result = if array.len() == 0 {
        Vec::new()
    } else if array.is_aligned() {
        let view = array.as_array();
        if shape.len() == 1 {
            let view = view
                .into_dimensionality::<Ix1>()
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            affine::points(affine, std::iter::once([view[0], view[1]])).map_err(error)?
        } else {
            let view = view
                .into_dimensionality::<Ix2>()
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            affine::points(affine, view.rows().into_iter().map(|row| [row[0], row[1]]))
                .map_err(error)?
        }
    } else {
        let mut values = Vec::new();
        values
            .try_reserve_exact(array.len())
            .map_err(|e| PyMemoryError::new_err(e.to_string()))?;
        numeric_array::visit(points, |value| {
            values.push(value.arithmetic_float());
            Ok(())
        })?;
        affine::points(affine, values.as_chunks::<2>().0.iter().copied()).map_err(error)?
    };
    Ok(
        ArrayD::from_shape_vec(IxDyn(&output_shape), result.into_flattened())
            .map_err(|e| PyValueError::new_err(e.to_string()))?
            .into_pyarray(py)
            .into_any(),
    )
}
