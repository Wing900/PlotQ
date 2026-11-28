//! Safe NumPy/PyO3 boundary; all retained coordinates are Rust-owned.

use matplotlib_gx_core::model::{Line2D, LineStyle, Point2};
use numpy::{IntoPyArray, PyArray2, PyReadonlyArray2, PyUntypedArrayMethods};
use pyo3::exceptions::{PyKeyError, PyMemoryError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::store::{LineStore, StoreError};

/// Private session for owned native line snapshots, not a public plotting API.
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct LineSession {
    pub(crate) store: LineStore,
    #[cfg(feature = "render")]
    pub(crate) owner: std::sync::Arc<()>,
}

#[pymethods]
impl LineSession {
    #[new]
    #[pyo3(signature = (max_lines=None, max_points=None))]
    fn new(max_lines: Option<usize>, max_points: Option<usize>) -> PyResult<Self> {
        Ok(Self {
            store: LineStore::new(max_lines, max_points).map_err(to_python_error)?,
            #[cfg(feature = "render")]
            owner: std::sync::Arc::new(()),
        })
    }

    /// Copy native-endian float64 (N,2) into Rust. Strides need not be contiguous.
    #[pyo3(signature = (xy, color=(0.0, 0.0, 0.0, 1.0), width_points=1.0, visible=true))]
    fn create_line(
        &mut self,
        xy: &Bound<'_, PyAny>,
        color: (f64, f64, f64, f64),
        width_points: f64,
        visible: bool,
    ) -> PyResult<u64> {
        // Closed is checked before reading Python payload metadata.
        self.store
            .preflight_create(0, LineStyle::default())
            .map_err(to_python_error)?;
        let style = make_style(color, width_points, visible)?;
        let points = copy_points(xy, |n| self.store.preflight_create(n, style))?;
        self.store.create(points, style).map_err(to_python_error)
    }

    /// Merge optional fields after checking the optimistic commit revision.
    #[pyo3(signature = (line_id, expected_revision, xy=None, color=None, width_points=None, visible=None))]
    fn update_line<'py>(
        mut slf: PyRefMut<'py, Self>,
        line_id: u64,
        expected_revision: u64,
        xy: Option<&Bound<'py, PyAny>>,
        color: Option<(f64, f64, f64, f64)>,
        width_points: Option<f64>,
        visible: Option<bool>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let py = slf.py();
        slf.store
            .preflight_update(line_id, expected_revision, None, None)
            .map_err(to_python_error)?;
        let current = slf.store.get(line_id).map_err(to_python_error)?.style();
        let style = if color.is_some() || width_points.is_some() || visible.is_some() {
            let c = current.color;
            Some(make_style(
                color.unwrap_or((
                    f64::from(c[0]),
                    f64::from(c[1]),
                    f64::from(c[2]),
                    f64::from(c[3]),
                )),
                width_points.unwrap_or(current.width_points),
                visible.unwrap_or(current.visible),
            )?)
        } else {
            None
        };
        slf.store
            .preflight_update(line_id, expected_revision, None, style)
            .map_err(to_python_error)?;
        let points = xy
            .map(|xy| {
                copy_points(xy, |n| {
                    slf.store
                        .preflight_update(line_id, expected_revision, Some(n), style)
                })
            })
            .transpose()?;
        slf.store
            .update(line_id, expected_revision, points, style)
            .map_err(to_python_error)?;
        info_dict(py, slf.store.get(line_id).map_err(to_python_error)?)
    }

    /// Read metadata without traversing coordinates.
    fn info<'py>(&self, py: Python<'py>, line_id: u64) -> PyResult<Bound<'py, PyDict>> {
        info_dict(py, self.store.get(line_id).map_err(to_python_error)?)
    }

    /// Return an independent NumPy copy; mutation cannot change native state.
    fn snapshot<'py>(&self, py: Python<'py>, line_id: u64) -> PyResult<Bound<'py, PyArray2<f64>>> {
        let points = self
            .store
            .get(line_id)
            .map_err(to_python_error)?
            .data()
            .points();
        let count = points
            .len()
            .checked_mul(2)
            .ok_or_else(|| PyMemoryError::new_err("snapshot length overflow"))?;
        let mut flat = Vec::new();
        flat.try_reserve_exact(count)
            .map_err(|_| PyMemoryError::new_err("snapshot allocation failed"))?;
        for point in points {
            flat.extend_from_slice(point);
        }
        let array = numpy::ndarray::Array2::from_shape_vec((points.len(), 2), flat)
            .map_err(|_| PyRuntimeError::new_err("internal snapshot shape mismatch"))?;
        Ok(array.into_pyarray(py))
    }

    /// Remove one native line; a missing ID returns false while still open.
    fn remove_line(&mut self, line_id: u64) -> PyResult<bool> {
        self.store.remove(line_id).map_err(to_python_error)
    }

    /// Drop live CPU resources. Idempotent and permanent.
    fn close(&mut self) {
        self.store.close();
    }

    /// CPU ownership counters, not GPU bytes, memory peaks or physical copies.
    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let stats = self.store.stats();
        let result = PyDict::new(py);
        result.set_item("closed", stats.closed)?;
        result.set_item("live_lines", stats.live_lines)?;
        result.set_item("live_points", stats.live_points)?;
        result.set_item("accepted_data_bytes", stats.accepted_data_bytes)?;
        Ok(result)
    }
}

fn copy_points(
    xy: &Bound<'_, PyAny>,
    preflight: impl FnOnce(usize) -> Result<(), StoreError>,
) -> PyResult<Vec<Point2>> {
    let array: PyReadonlyArray2<'_, f64> = xy.extract()?;
    if !array.dtype().getattr("isnative")?.extract::<bool>()? {
        return Err(PyTypeError::new_err(
            "coordinates require native-endian float64",
        ));
    }
    let view = array.as_array();
    if view.ncols() != 2 {
        return Err(PyValueError::new_err("coordinates require shape (N, 2)"));
    }
    preflight(view.nrows()).map_err(to_python_error)?;
    let mut points = Vec::new();
    points
        .try_reserve_exact(view.nrows())
        .map_err(|_| PyMemoryError::new_err("coordinate allocation failed"))?;
    for row in view.outer_iter() {
        points.push([row[0], row[1]]);
    }
    Ok(points)
}

fn make_style(
    color: (f64, f64, f64, f64),
    width_points: f64,
    visible: bool,
) -> PyResult<LineStyle> {
    let color = [color.0, color.1, color.2, color.3];
    if color
        .iter()
        .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
    {
        return Err(PyValueError::new_err(
            "RGBA components must be finite in [0, 1]",
        ));
    }
    Ok(LineStyle {
        color: color.map(|c| c as f32),
        width_points,
        visible,
    })
}

fn info_dict<'py>(py: Python<'py>, line: &Line2D) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    let revisions = line.revisions();
    let style = line.style();
    let c = style.color;
    result.set_item("id", line.id().value())?;
    result.set_item("revision", revisions.commit.value())?;
    result.set_item("data_revision", revisions.data.value())?;
    result.set_item("style_revision", revisions.style.value())?;
    result.set_item("point_count", line.data().points().len())?;
    result.set_item("color", (c[0], c[1], c[2], c[3]))?;
    result.set_item("width_points", style.width_points)?;
    result.set_item("visible", style.visible)?;
    Ok(result)
}

fn to_python_error(error: StoreError) -> PyErr {
    match error {
        StoreError::Closed => PyRuntimeError::new_err(error.to_string()),
        StoreError::UnknownLine(id) => PyKeyError::new_err(id),
        StoreError::Allocation => PyMemoryError::new_err(error.to_string()),
        _ => PyValueError::new_err(error.to_string()),
    }
}
