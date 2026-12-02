//! Private, CPU-owned marker collections. Import/construction never initializes a GPU.
use std::collections::HashMap;

use matplotlib_gx_core::render::primitives::marker::{
    MarkerColor, MarkerGeometry, MarkerHandle, MarkerPointStyle, MarkerScene, MarkerShape,
    MarkerStyle,
};
use numpy::{IntoPyArray, PyArray2, PyReadonlyArray1, PyReadonlyArray2, PyUntypedArrayMethods};
use pyo3::exceptions::{PyKeyError, PyMemoryError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

mod marker_selection;

type Rgba = (u8, u8, u8, u8);

#[derive(Clone, Copy)]
struct Entry {
    handle: MarkerHandle,
    revision: u64,
}

/// Session-local public IDs never expose/reuse native slots.
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct CollectionSession {
    pub(crate) scene: MarkerScene,
    pub(crate) owner: std::sync::Arc<()>,
    entries: HashMap<u64, Entry>,
    next_id: u64,
    closed: bool,
    max_collections: Option<usize>,
    max_points: Option<usize>,
    live_points: usize,
    accepted_data_bytes: u64,
}

#[pymethods]
impl CollectionSession {
    /// Select and compact finite marker coordinates without Python path solving.
    fn select_markers<'py>(
        &self,
        py: Python<'py>,
        points: PyReadonlyArray2<'py, f64>,
        mode: &str,
        parameters: &Bound<'py, PyAny>,
        affine: [f64; 6],
        axes_size: [f64; 2],
    ) -> PyResult<Bound<'py, PyArray2<f64>>> {
        self.require_open()?;
        marker_selection::select(py, points, mode, parameters, affine, axes_size)
    }

    #[new]
    #[pyo3(signature = (max_collections=None, max_points=None))]
    fn new(max_collections: Option<usize>, max_points: Option<usize>) -> Self {
        Self {
            scene: MarkerScene::new(),
            owner: std::sync::Arc::new(()),
            entries: HashMap::new(),
            next_id: 1,
            closed: false,
            max_collections,
            max_points,
            live_points: 0,
            accepted_data_bytes: 0,
        }
    }

    #[pyo3(signature = (xy, geometry=("o",36.0,72.0), face=(0,0,0,255), edge=None, linewidth=0.0, point_styles=None))]
    fn create_collection(
        &mut self,
        xy: &Bound<'_, PyAny>,
        geometry: (&str, f64, f64),
        face: Rgba,
        edge: Option<Rgba>,
        linewidth: f64,
        point_styles: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<u64> {
        self.require_open()?;
        if self
            .max_collections
            .is_some_and(|max| self.entries.len() >= max)
        {
            return Err(PyValueError::new_err("collection budget exceeded"));
        }
        let next = self.next_id.checked_add(1).ok_or_else(overflow)?;
        let geometry = crate::collections::geometry(geometry.0, geometry.1, geometry.2)?;
        let style = style(face, edge, linewidth)?;
        let points = copy_points(xy, |n| self.accounting(0, n).map(|_| ()))?;
        let attributes = point_styles
            .map(|a| copy_styles(a, points.len()))
            .transpose()?;
        let (live, bytes) = self.accounting(0, points.len())?;
        self.entries
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err("collection map allocation failed"))?;
        let handle = self
            .scene
            .insert(points, geometry, style)
            .map_err(native_error)?;
        if let Some(attributes) = attributes
            && let Err(error) = self.scene.set_point_styles(handle, None, attributes)
        {
            let _ = self.scene.remove(handle);
            return Err(native_error(error));
        }
        let id = self.next_id;
        self.entries.insert(
            id,
            Entry {
                handle,
                revision: 0,
            },
        );
        self.next_id = next;
        self.live_points = live;
        self.accepted_data_bytes = bytes;
        Ok(id)
    }

    fn set_offsets<'py>(
        &mut self,
        py: Python<'py>,
        collection_id: u64,
        expected_revision: u64,
        xy: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(collection_id, expected_revision)?;
        let revision = entry.revision.checked_add(1).ok_or_else(overflow)?;
        let old = self.scene.points(entry.handle).map_err(native_error)?.len();
        let points = copy_points(xy, |n| self.accounting(old, n).map(|_| ()))?;
        let (live, bytes) = self.accounting(old, points.len())?;
        self.scene
            .set_positions(entry.handle, points)
            .map_err(native_error)?;
        self.entries
            .insert(collection_id, Entry { revision, ..entry });
        self.live_points = live;
        self.accepted_data_bytes = bytes;
        self.info(py, collection_id)
    }

    #[pyo3(signature = (collection_id, expected_revision, point_styles, xy=None))]
    fn set_point_styles<'py>(
        &mut self,
        py: Python<'py>,
        collection_id: u64,
        expected_revision: u64,
        point_styles: &Bound<'py, PyAny>,
        xy: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(collection_id, expected_revision)?;
        let revision = entry.revision.checked_add(1).ok_or_else(overflow)?;
        let old = self.scene.points(entry.handle).map_err(native_error)?.len();
        let points = xy
            .map(|xy| copy_points(xy, |n| self.accounting(old, n).map(|_| ())))
            .transpose()?;
        let count = points.as_ref().map_or(old, Vec::len);
        let attributes = copy_styles(point_styles, count)?;
        let (live, bytes) = if points.is_some() {
            self.accounting(old, count)?
        } else {
            (self.live_points, self.accepted_data_bytes)
        };
        self.scene
            .set_point_styles(entry.handle, points, attributes)
            .map_err(native_error)?;
        self.entries
            .insert(collection_id, Entry { revision, ..entry });
        self.live_points = live;
        self.accepted_data_bytes = bytes;
        self.info(py, collection_id)
    }

    #[pyo3(signature = (collection_id, expected_revision, face, edge=None, linewidth=0.0))]
    fn set_style<'py>(
        &mut self,
        py: Python<'py>,
        collection_id: u64,
        expected_revision: u64,
        face: Rgba,
        edge: Option<Rgba>,
        linewidth: f64,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(collection_id, expected_revision)?;
        let style = style(face, edge, linewidth)?;
        if self.scene.style(entry.handle).map_err(native_error)? != style {
            let revision = entry.revision.checked_add(1).ok_or_else(overflow)?;
            self.scene
                .set_style(entry.handle, style)
                .map_err(native_error)?;
            self.entries
                .insert(collection_id, Entry { revision, ..entry });
        }
        self.info(py, collection_id)
    }

    fn set_geometry<'py>(
        &mut self,
        py: Python<'py>,
        collection_id: u64,
        expected_revision: u64,
        shape: &str,
        size: f64,
        dpi: f64,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(collection_id, expected_revision)?;
        let geometry = geometry(shape, size, dpi)?;
        if self.scene.geometry(entry.handle).map_err(native_error)? != geometry {
            let revision = entry.revision.checked_add(1).ok_or_else(overflow)?;
            self.scene
                .set_geometry(entry.handle, geometry)
                .map_err(native_error)?;
            self.entries
                .insert(collection_id, Entry { revision, ..entry });
        }
        self.info(py, collection_id)
    }

    fn info<'py>(&self, py: Python<'py>, collection_id: u64) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.entry(collection_id)?;
        let g = self.scene.geometry(entry.handle).map_err(native_error)?;
        let s = self.scene.style(entry.handle).map_err(native_error)?;
        let result = PyDict::new(py);
        result.set_item("id", collection_id)?;
        result.set_item("revision", entry.revision)?;
        result.set_item(
            "data_revision",
            self.scene
                .data_revision(entry.handle)
                .map_err(native_error)?,
        )?;
        result.set_item(
            "style_revision",
            self.scene
                .style_revision(entry.handle)
                .map_err(native_error)?,
        )?;
        result.set_item(
            "shape_revision",
            self.scene
                .shape_revision(entry.handle)
                .map_err(native_error)?,
        )?;
        result.set_item(
            "point_count",
            self.scene.points(entry.handle).map_err(native_error)?.len(),
        )?;
        result.set_item(
            "shape",
            match g.shape {
                MarkerShape::Circle => "o",
                MarkerShape::Square => "s",
                MarkerShape::Triangle => "^",
                MarkerShape::Horizontal => "_",
                MarkerShape::Vertical => "|",
            },
        )?;
        result.set_item("size", g.size)?;
        result.set_item("dpi", g.dpi)?;
        result.set_item("face", rgba(s.face))?;
        result.set_item("edge", rgba(s.edge))?;
        result.set_item("linewidth", s.linewidth_points)?;
        Ok(result)
    }

    fn snapshot<'py>(
        &self,
        py: Python<'py>,
        collection_id: u64,
    ) -> PyResult<Bound<'py, PyArray2<f64>>> {
        let entry = self.entry(collection_id)?;
        let points = self.scene.points(entry.handle).map_err(native_error)?;
        let length = points.len().checked_mul(2).ok_or_else(overflow)?;
        let mut flat = Vec::new();
        flat.try_reserve_exact(length)
            .map_err(|_| PyMemoryError::new_err("snapshot allocation failed"))?;
        for point in points {
            flat.extend_from_slice(point);
        }
        let array = numpy::ndarray::Array2::from_shape_vec((points.len(), 2), flat)
            .map_err(|_| PyRuntimeError::new_err("internal collection snapshot shape mismatch"))?;
        Ok(array.into_pyarray(py))
    }

    fn remove_collection(&mut self, collection_id: u64) -> PyResult<bool> {
        self.require_open()?;
        let Some(entry) = self.entries.get(&collection_id).copied() else {
            return Ok(false);
        };
        let count = self.scene.points(entry.handle).map_err(native_error)?.len();
        self.scene.remove(entry.handle).map_err(native_error)?;
        self.entries.remove(&collection_id);
        self.live_points -= count;
        Ok(true)
    }

    fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            self.entries.clear();
            self.scene = MarkerScene::new();
            self.live_points = 0;
        }
    }

    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let result = PyDict::new(py);
        result.set_item("closed", self.closed)?;
        result.set_item("live_collections", self.entries.len())?;
        result.set_item("live_points", self.live_points)?;
        result.set_item("accepted_data_bytes", self.accepted_data_bytes)?;
        Ok(result)
    }
}

impl CollectionSession {
    pub(crate) fn handle(&self, id: u64) -> PyResult<MarkerHandle> {
        Ok(self.entry(id)?.handle)
    }

    pub(crate) fn require_open(&self) -> PyResult<()> {
        if self.closed {
            Err(PyRuntimeError::new_err("collection session closed"))
        } else {
            Ok(())
        }
    }

    fn entry(&self, id: u64) -> PyResult<Entry> {
        self.require_open()?;
        self.entries
            .get(&id)
            .copied()
            .ok_or_else(|| PyKeyError::new_err(id))
    }

    fn checked(&self, id: u64, expected: u64) -> PyResult<Entry> {
        let entry = self.entry(id)?;
        if entry.revision != expected {
            return Err(PyValueError::new_err("collection revision conflict"));
        }
        Ok(entry)
    }

    fn accounting(&self, old: usize, count: usize) -> PyResult<(usize, u64)> {
        let live = self
            .live_points
            .checked_sub(old)
            .and_then(|n| n.checked_add(count))
            .ok_or_else(overflow)?;
        if self.max_points.is_some_and(|max| live > max) {
            return Err(PyValueError::new_err("collection point budget exceeded"));
        }
        let bytes = u64::try_from(count)
            .ok()
            .and_then(|n| n.checked_mul(16))
            .and_then(|n| self.accepted_data_bytes.checked_add(n))
            .ok_or_else(overflow)?;
        Ok((live, bytes))
    }
}

fn copy_points(
    xy: &Bound<'_, PyAny>,
    preflight: impl FnOnce(usize) -> PyResult<()>,
) -> PyResult<Vec<[f64; 2]>> {
    // MaskedArray inherits ndarray: extracting its storage alone would silently discard masks.
    if xy.hasattr("mask")? {
        return Err(PyTypeError::new_err("masked coordinates unsupported"));
    }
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
    preflight(view.nrows())?;
    let mut points = Vec::new();
    points
        .try_reserve_exact(view.nrows())
        .map_err(|_| PyMemoryError::new_err("coordinate allocation failed"))?;
    for row in view.outer_iter() {
        points.push([row[0], row[1]]);
    }
    Ok(points)
}

fn geometry(shape: &str, size: f64, dpi: f64) -> PyResult<MarkerGeometry> {
    let shape = match shape {
        "o" => MarkerShape::Circle,
        "s" => MarkerShape::Square,
        "^" => MarkerShape::Triangle,
        "_" => MarkerShape::Horizontal,
        "|" => MarkerShape::Vertical,
        _ => {
            return Err(PyValueError::new_err(
                "collection profile supports circle 'o', square 's' and triangle '^'",
            ));
        }
    };
    if !size.is_finite() || size < 0. || !dpi.is_finite() || dpi <= 0. {
        return Err(PyValueError::new_err(
            "size must be finite nonnegative and dpi finite positive",
        ));
    }
    Ok(MarkerGeometry { shape, size, dpi })
}

fn style(face: Rgba, edge: Option<Rgba>, linewidth: f64) -> PyResult<MarkerStyle> {
    let c = |v: Rgba| MarkerColor::new(v.0, v.1, v.2, v.3);
    let style = MarkerStyle::outlined(c(face), c(edge.unwrap_or((0, 0, 0, 0))), linewidth);
    style.validate().map_err(native_error)?;
    Ok(style)
}
fn rgba(c: MarkerColor) -> Rgba {
    (c.r, c.g, c.b, c.a)
}
fn overflow() -> PyErr {
    PyValueError::new_err("collection integer/accounting overflow")
}
fn native_error(error: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(error.to_string())
}

fn copy_styles(payload: &Bound<'_, PyAny>, count: usize) -> PyResult<Vec<MarkerPointStyle>> {
    let arrays: Vec<Bound<'_, PyAny>> = payload.extract()?;
    if arrays.len() != 4 {
        return Err(PyValueError::new_err(
            "point styles require sizes,faces,edges,widths",
        ));
    }
    for array in arrays {
        if array.hasattr("mask")?
            || !array
                .getattr("dtype")?
                .getattr("isnative")?
                .extract::<bool>()?
        {
            return Err(PyTypeError::new_err(
                "point attributes require unmasked native-endian float64 arrays",
            ));
        }
    }
    let (sizes, faces, edges, widths): (
        PyReadonlyArray1<'_, f64>,
        PyReadonlyArray2<'_, f64>,
        PyReadonlyArray2<'_, f64>,
        PyReadonlyArray1<'_, f64>,
    ) = payload.extract()?;
    let sizes = sizes.as_array();
    let faces = faces.as_array();
    let edges = edges.as_array();
    let widths = widths.as_array();
    if faces.ncols() != 4 || edges.ncols() != 4 {
        return Err(PyValueError::new_err("point colors require (N,4)"));
    }
    for length in [sizes.len(), faces.nrows(), edges.nrows(), widths.len()] {
        if length != 0 && length != 1 && length != count {
            return Err(PyValueError::new_err(
                "point attribute length requires 0,1 or point count",
            ));
        }
    }
    if count > 0 && sizes.is_empty() {
        return Err(PyValueError::new_err(
            "nonempty markers require size values",
        ));
    }
    // Validate all source cells, even when count=0, before any scene mutation.
    if sizes
        .iter()
        .chain(widths.iter())
        .any(|v| !v.is_finite() || *v < 0.)
        || faces
            .iter()
            .chain(edges.iter())
            .any(|v| !v.is_finite() || !(0. ..=1.).contains(v))
    {
        return Err(PyValueError::new_err(
            "point styles require finite nonnegative sizes/widths and RGBA in [0,1]",
        ));
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(count)
        .map_err(|_| PyMemoryError::new_err("point styles allocation failed"))?;
    let color = |array: &numpy::ndarray::ArrayView2<'_, f64>, index: usize| {
        if array.nrows() == 0 {
            return MarkerColor::new(0, 0, 0, 0);
        }
        let row = array.row(index % array.nrows());
        let c = |n| (row[n] * 255.).round_ties_even() as u8;
        MarkerColor::new(c(0), c(1), c(2), c(3))
    };
    for index in 0..count {
        output.push(MarkerPointStyle {
            size: sizes[index % sizes.len()],
            style: MarkerStyle::outlined(
                color(&faces, index),
                color(&edges, index),
                if widths.is_empty() {
                    0.
                } else {
                    widths[index % widths.len()]
                },
            ),
        });
    }
    Ok(output)
}
