//! Owned marker selection boundary; all sampling and finite filtering are native.
use matplotlib_gx_core::geometry::markevery::{MarkEvery, select_markers};
use numpy::{IntoPyArray, PyArray2, PyReadonlyArray2, ndarray::Array2};
use pyo3::{exceptions::PyValueError, prelude::*};

pub(super) fn select<'py>(
    py: Python<'py>,
    points: PyReadonlyArray2<'py, f64>,
    mode: &str,
    parameters: &Bound<'py, PyAny>,
    affine: [f64; 6],
    axes_size: [f64; 2],
) -> PyResult<Bound<'py, PyArray2<f64>>> {
    let view = points.as_array();
    if view.ncols() != 2 {
        return Err(PyValueError::new_err("marker points require shape (N,2)"));
    }
    let points: Vec<[f64; 2]> = view
        .rows()
        .into_iter()
        .map(|row| [row[0], row[1]])
        .collect();
    let indices;
    let mask;
    let selection = match mode {
        "all" => MarkEvery::All,
        "slice" => {
            let (start, stop, step): (Option<i64>, Option<i64>, i64) = parameters.extract()?;
            MarkEvery::Slice { start, stop, step }
        }
        "distance" => {
            let (start, step): (f64, f64) = parameters.extract()?;
            MarkEvery::Distance { start, step }
        }
        "indices" => {
            indices = parameters.extract::<Vec<i64>>()?;
            MarkEvery::Indices(&indices)
        }
        "mask" => {
            mask = parameters.extract::<Vec<bool>>()?;
            MarkEvery::Mask(&mask)
        }
        _ => return Err(PyValueError::new_err("unknown marker selection mode")),
    };
    let selected = select_markers(&points, selection, affine, axes_size)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    let count = selected.len();
    let output: Vec<f64> = selected
        .into_iter()
        .flat_map(|index| points[index])
        .collect();
    let array = Array2::from_shape_vec((count, 2), output)
        .map_err(|error| PyValueError::new_err(error.to_string()))?;
    Ok(array.into_pyarray(py))
}
