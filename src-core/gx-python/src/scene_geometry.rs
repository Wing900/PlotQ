//! CPU-only owned 3D input preparation shared by scene adapters.
use crate::numeric_array;
use matplotlib_gx_core::geometry::scene3d::{self as core, Error};
use numpy::{IntoPyArray, PyReadonlyArray1, PyReadonlyArray2, PyReadonlyArray3, ndarray::Array2};
use pyo3::{
    exceptions::{PyMemoryError, PyValueError},
    prelude::*,
};

fn unsupported(py: Python<'_>, message: &str) -> PyErr {
    match py
        .import("matplotlib_gx.frontend.errors")
        .and_then(|m| m.getattr("UnsupportedProfileError"))
        .and_then(|kind| kind.call1((message,)))
    {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}
fn error(py: Python<'_>, failure: Error, surface: bool) -> PyErr {
    match failure {
        Error::Capacity => PyMemoryError::new_err("3D input allocation exceeds capacity"),
        Error::NonFinite => unsupported(
            py,
            if surface {
                "GX surface requires finite vertices"
            } else {
                "GX Line3D requires finite XYZ"
            },
        ),
        Error::Length => unsupported(py, "GX Line3D requires equal-length XYZ"),
        Error::Perimeter => unsupported(py, "GX surface requires contiguous polygon perimeters"),
        Error::IndexCapacity => unsupported(py, "GX surface exceeds index capacity"),
        Error::MaskShape => PyValueError::new_err("invalid surface padding shape"),
        Error::Shape => unsupported(py, "GX surface requires official polygon faces"),
    }
}
fn values(source: &Bound<'_, PyAny>) -> PyResult<(Vec<usize>, Vec<f64>)> {
    let mut values = Vec::new();
    let declaration = numeric_array::visit(source, |entry| {
        values.push(entry.arithmetic_float());
        Ok(())
    })?;
    if declaration.kind != 'f' || declaration.bytes != 8 {
        return Err(PyValueError::new_err(
            "3D geometry requires declared float64 storage",
        ));
    }
    Ok((declaration.shape, values))
}
fn points(source: &Bound<'_, PyAny>) -> PyResult<Vec<[f64; 3]>> {
    let (shape, values) = values(source)?;
    if shape.len() != 2 || shape[1] != 3 {
        return Err(PyValueError::new_err("expected XYZ shape (N,3)"));
    }
    Ok(values.as_chunks::<3>().0.to_vec())
}
fn point_array<'py>(py: Python<'py>, points: Vec<[f64; 3]>) -> PyResult<Bound<'py, PyAny>> {
    let count = points.len();
    let result = Array2::from_shape_vec((count, 3), points.into_flattened())
        .map_err(|e| PyValueError::new_err(e.to_string()))?
        .into_pyarray(py)
        .into_any();
    result.call_method1("setflags", (false,))?;
    Ok(result)
}
/// Ephemeral validated source reference. No NumPy memory borrow survives capture;
/// the original inputs remain live until the final owned interleaving boundary.
#[pyclass(frozen, module = "matplotlib_gx._native")]
pub(crate) struct SceneCoordinateColumn(Py<PyAny>);
fn aligned(source: &Bound<'_, PyAny>) -> PyResult<bool> {
    source.getattr("flags")?.getattr("aligned")?.extract()
}
#[pyfunction]
pub(crate) fn scene_coordinate_column(
    py: Python<'_>,
    source: &Bound<'_, PyAny>,
) -> PyResult<SceneCoordinateColumn> {
    let mut finite = true;
    let declaration = numeric_array::visit(source, |entry| {
        finite &= core::finite_coordinate(entry.arithmetic_float());
        Ok(())
    })?;
    if declaration.kind != 'f' || declaration.bytes != 8 {
        return Err(PyValueError::new_err(
            "3D geometry requires declared float64 storage",
        ));
    }
    if declaration.shape.len() != 1 {
        return Err(unsupported(
            py,
            "GX Line3D requires one-dimensional numeric XYZ",
        ));
    }
    if !finite {
        return Err(error(py, Error::NonFinite, false));
    }
    Ok(SceneCoordinateColumn(source.clone().unbind()))
}
fn same_previous(source: &Bound<'_, PyAny>, expected: &[[f64; 3]]) -> PyResult<bool> {
    if aligned(source)? {
        let array: PyReadonlyArray2<'_, f64> = source.extract()?;
        let view = array.as_array();
        return Ok(view.ncols() == 3
            && view.nrows() == expected.len()
            && view
                .rows()
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a[0] == b[0] && a[1] == b[1] && a[2] == b[2]));
    }
    Ok(core::same_points(&points(source)?, expected))
}
#[pyfunction]
pub(crate) fn scene_mask_clear(source: &Bound<'_, PyAny>) -> PyResult<bool> {
    let mut clear = true;
    numeric_array::visit(source, |entry| {
        clear &= entry.integer()? == 0;
        Ok(())
    })?;
    Ok(clear)
}
#[pyfunction]
#[pyo3(signature=(columns,previous=None))]
pub(crate) fn scene_coordinates<'py>(
    py: Python<'py>,
    columns: Vec<PyRef<'py, SceneCoordinateColumn>>,
    previous: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let [x, y, z] = columns.as_slice() else {
        return Err(PyValueError::new_err(
            "three coordinate columns are required",
        ));
    };
    let source = [x.0.bind(py), y.0.bind(py), z.0.bind(py)];
    let output = if aligned(source[0])? && aligned(source[1])? && aligned(source[2])? {
        let x: PyReadonlyArray1<'_, f64> = source[0].extract()?;
        let y: PyReadonlyArray1<'_, f64> = source[1].extract()?;
        let z: PyReadonlyArray1<'_, f64> = source[2].extract()?;
        let (x, y, z) = (x.as_array(), y.as_array(), z.as_array());
        core::coordinates(x.iter().copied(), y.iter().copied(), z.iter().copied())
    } else {
        // Unaligned storage uses the shared bounded byte reader. No unaligned
        // f64 reference is constructed; this exceptional transport owns copies.
        let (_, x) = values(source[0])?;
        let (_, y) = values(source[1])?;
        let (_, z) = values(source[2])?;
        core::coordinates(x.into_iter(), y.into_iter(), z.into_iter())
    }
    .map_err(|e| error(py, e, false))?;
    if let Some(previous) = previous
        && same_previous(previous, &output)?
    {
        return Ok(previous.clone());
    }
    point_array(py, output)
}
#[pyfunction]
#[pyo3(signature=(faces,invalid,previous_xyz=None,previous_indices=None))]
pub(crate) fn scene_surface_geometry<'py>(
    py: Python<'py>,
    faces: &Bound<'py, PyAny>,
    invalid: &Bound<'py, PyAny>,
    previous_xyz: Option<&Bound<'py, PyAny>>,
    previous_indices: Option<&Bound<'py, PyAny>>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let shape = faces.getattr("shape")?.extract::<Vec<usize>>()?;
    if shape.len() != 3 || shape[2] != 3 {
        return Err(unsupported(
            py,
            "GX surface requires official polygon faces",
        ));
    }
    let faces = if aligned(faces)? {
        let array: PyReadonlyArray3<'_, f64> = faces.extract()?;
        let view = array.as_array();
        (0..shape[0])
            .flat_map(|row| {
                let view = &view;
                (0..shape[1]).map(move |column| {
                    [
                        view[[row, column, 0]],
                        view[[row, column, 1]],
                        view[[row, column, 2]],
                    ]
                })
            })
            .collect::<Vec<_>>()
    } else {
        let (_, flat) = values(faces)?;
        flat.as_chunks::<3>().0.to_vec()
    };
    let mut mask = Vec::new();
    let declaration = numeric_array::visit(invalid, |entry| {
        mask.push(entry.integer()? != 0);
        Ok(())
    })?;
    let result = core::surface(faces, [shape[0], shape[1]], &mask, &declaration.shape)
        .map_err(|e| error(py, e, true))?;
    if let (Some(previous), Some(indices)) = (previous_xyz, previous_indices) {
        let same_indices = if aligned(indices)? {
            let old: PyReadonlyArray1<'_, u32> = indices.extract()?;
            old.as_array()
                .iter()
                .copied()
                .eq(result.indices.iter().copied())
        } else {
            let mut old = Vec::new();
            numeric_array::visit(indices, |entry| {
                old.push(entry.integer()?);
                Ok(())
            })?;
            result.indices.iter().copied().map(i128::from).eq(old)
        };
        if same_previous(previous, &result.vertices)? && same_indices {
            return Ok((previous.clone(), indices.clone()));
        }
    }
    let xyz = point_array(py, result.vertices)?;
    let indices = result.indices.into_pyarray(py).into_any();
    indices.call_method1("setflags", (false,))?;
    Ok((xyz, indices))
}
