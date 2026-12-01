//! Bulk owned standard QuadMesh coordinates and per-cell fill colors.
use super::{FillSession, error};
use matplotlib_gx_core::render::primitives::fill::{FillMesh, FillStyle};
use numpy::{PyReadonlyArray2, PyReadonlyArray3, PyUntypedArrayMethods};
use pyo3::{
    exceptions::{PyMemoryError, PyRuntimeError, PyTypeError},
    prelude::*,
    types::PyDict,
};
use std::sync::Arc;
const WHITE: [u8; 4] = [255; 4];
struct Coordinates {
    height: usize,
    width: usize,
    points: Vec<[f64; 2]>,
}
impl Coordinates {
    fn cells(&self) -> PyResult<usize> {
        (self.height - 1)
            .checked_mul(self.width - 1)
            .ok_or_else(|| error("grid cell count overflow"))
    }
    fn bytes(&self) -> PyResult<u64> {
        u64::try_from(
            self.points
                .len()
                .checked_mul(16)
                .ok_or_else(|| error("grid bytes overflow"))?,
        )
        .map_err(error)
    }
    fn meshes(&self, snap: Option<[f64; 4]>) -> PyResult<Vec<FillMesh>> {
        if let Some(t) = snap
            && (t.iter().any(|v| !v.is_finite()) || t[0] == 0. || t[1] == 0.)
        {
            return Err(error("invalid snap affine"));
        }
        let mut meshes = Vec::new();
        meshes
            .try_reserve_exact(self.cells()?)
            .map_err(|_| PyMemoryError::new_err("grid mesh allocation"))?;
        for row in 0..self.height - 1 {
            for column in 0..self.width - 1 {
                let i = row * self.width + column;
                let p = [
                    self.points[i],
                    self.points[i + 1],
                    self.points[i + self.width + 1],
                    self.points[i + self.width],
                ];
                let raw = cell(p)?;
                if let Some(t) = snap {
                    let snapped = p.map(|p| {
                        [
                            ((p[0] * t[0] + t[2] + 0.5).floor() - t[2]) / t[0],
                            ((p[1] * t[1] + t[3] + 0.5).floor() - t[3]) / t[1],
                        ]
                    });
                    if snapped.iter().flatten().any(|v| !v.is_finite()) {
                        return Err(error("nonfinite snapped geometry"));
                    }
                    meshes.push(cell(snapped)?);
                } else {
                    meshes.push(raw);
                }
            }
        }
        Ok(meshes)
    }
}
fn cell(p: [[f64; 2]; 4]) -> PyResult<FillMesh> {
    // Collinear/repeated corners have no area. Keep an empty mesh/handle so
    // cell/color indices stay stable through snap and masked-color changes.
    let a = p[0];
    let b = p.iter().copied().find(|v| *v != a).unwrap_or(a);
    let scale = p
        .iter()
        .flat_map(|q| [(q[0] - a[0]).abs(), (q[1] - a[1]).abs()])
        .fold(0.0_f64, f64::max);
    let collinear = scale == 0.
        || p.iter().all(|q| {
            ((b[0] - a[0]) / scale) * ((q[1] - a[1]) / scale)
                - ((b[1] - a[1]) / scale) * ((q[0] - a[0]) / scale)
                == 0.
        });
    if collinear {
        FillMesh::compound(&[]).map_err(error)
    } else {
        FillMesh::polygon(&p).map_err(error)
    }
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct RenderGrid {
    source: Coordinates,
    colors: Vec<[u8; 4]>,
    snap: Option<[f64; 4]>,
    owner: Arc<()>,
    id: u64,
    revision: u64,
    rebuilds: u64,
    closed: bool,
}
#[pymethods]
impl RenderGrid {
    #[new]
    #[pyo3(signature=(fills,coordinates,facecolors,snap_transform=None))]
    fn new(
        fills: &mut FillSession,
        coordinates: &Bound<'_, PyAny>,
        facecolors: &Bound<'_, PyAny>,
        snap_transform: Option<[f64; 4]>,
    ) -> PyResult<Self> {
        fills.require_open()?;
        fills
            .bulk_entries
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err("grid authority allocation"))?;
        let source = copy_coordinates(coordinates)?;
        let colors = copy_colors(facecolors, source.cells()?)?;
        let meshes = source.meshes(snap_transform)?;
        let bytes = source.bytes()?;
        let id = fills.create_owned(meshes, WHITE, bytes)?;
        fills.bulk_entries.insert(id);
        let grid = Self {
            source,
            colors,
            snap: snap_transform,
            owner: fills.owner.clone(),
            id,
            revision: 0,
            rebuilds: 1,
            closed: false,
        };
        grid.apply_colors(fills)?;
        Ok(grid)
    }
    #[pyo3(signature=(fills,coordinates=None,facecolors=None,snap_transform=None))]
    fn sync(
        &mut self,
        fills: &mut FillSession,
        coordinates: Option<&Bound<'_, PyAny>>,
        facecolors: Option<&Bound<'_, PyAny>>,
        snap_transform: Option<[f64; 4]>,
    ) -> PyResult<()> {
        self.check(fills)?;
        fills.checked(self.id, self.revision)?;
        if let Some(t) = snap_transform
            && (t.iter().any(|v| !v.is_finite()) || t[0] == 0. || t[1] == 0.)
        {
            return Err(error("invalid snap affine"));
        }
        let source = coordinates.map(copy_coordinates).transpose()?;
        let effective = source.as_ref().unwrap_or(&self.source);
        let count = effective.cells()?;
        let colors = facecolors.map(|v| copy_colors(v, count)).transpose()?;
        validate_count(colors.as_ref().unwrap_or(&self.colors).len(), count)?;
        let geometry = source.is_some() || snap_transform != self.snap;
        let meshes = if geometry {
            Some(effective.meshes(snap_transform)?)
        } else {
            None
        };
        let bytes = source
            .as_ref()
            .map(Coordinates::bytes)
            .transpose()?
            .unwrap_or(0);
        fills
            .accepted_data_bytes
            .checked_add(bytes)
            .ok_or_else(|| error("grid bytes overflow"))?;
        let changed = colors.as_ref().is_some_and(|c| *c != self.colors);
        let revision = self
            .revision
            .checked_add(u64::from(geometry || changed))
            .ok_or_else(|| error("grid revision overflow"))?;
        let rebuilds = self
            .rebuilds
            .checked_add(u64::from(geometry))
            .ok_or_else(|| error("grid rebuild overflow"))?;
        for &h in &fills.entry(self.id)?.handles {
            fills.scene.style(h).map_err(error)?;
        }
        if let Some(meshes) = meshes {
            fills.replace_owned(self.id, self.revision, meshes, WHITE, bytes)?;
        }
        if let Some(source) = source {
            self.source = source;
        }
        if let Some(colors) = colors {
            self.colors = colors;
        }
        if geometry || changed {
            self.apply_colors(fills)?;
            fills
                .entries
                .get_mut(&self.id)
                .ok_or_else(|| error("grid identity disappeared"))?
                .revision = revision;
        }
        self.snap = snap_transform;
        self.revision = revision;
        self.rebuilds = rebuilds;
        Ok(())
    }
    fn info<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("id", self.id)?;
        d.set_item("revision", self.revision)?;
        d.set_item("rows", self.source.height - 1)?;
        d.set_item("columns", self.source.width - 1)?;
        d.set_item("cells", self.source.cells()?)?;
        d.set_item("rebuilds", self.rebuilds)?;
        d.set_item("snap", self.snap.is_some())?;
        d.set_item("closed", self.closed)?;
        Ok(d)
    }
    fn close(&mut self, fills: &mut FillSession) -> PyResult<()> {
        if !Arc::ptr_eq(&self.owner, &fills.owner) {
            return Err(error("foreign grid session"));
        }
        if self.closed {
            return Ok(());
        }
        if !fills.closed {
            fills.remove_collection(self.id)?;
        }
        self.source.points = Vec::new();
        self.colors = Vec::new();
        self.closed = true;
        Ok(())
    }
}
impl RenderGrid {
    fn check(&self, fills: &FillSession) -> PyResult<()> {
        if self.closed {
            return Err(PyRuntimeError::new_err("grid closed"));
        }
        if !Arc::ptr_eq(&self.owner, &fills.owner) {
            return Err(error("foreign grid session"));
        }
        fills.require_open()
    }
    fn apply_colors(&self, fills: &mut FillSession) -> PyResult<()> {
        let handles = &fills
            .entries
            .get(&self.id)
            .ok_or_else(|| error("grid identity disappeared"))?
            .handles;
        for &h in handles {
            fills.scene.style(h).map_err(error)?;
        }
        // Disjoint field borrows avoid allocation after publishing geometry.
        for (i, &h) in handles.iter().enumerate() {
            let color = if self.colors.is_empty() {
                [0; 4]
            } else {
                self.colors[i % self.colors.len()]
            };
            fills
                .scene
                .set_style(h, FillStyle { color, clip: None })
                .map_err(error)?;
        }
        Ok(())
    }
}
fn copy_coordinates(value: &Bound<'_, PyAny>) -> PyResult<Coordinates> {
    if value.hasattr("mask")? {
        return Err(PyTypeError::new_err(
            "grid coordinates require unmasked ndarray",
        ));
    }
    let a = value.extract::<PyReadonlyArray3<'_, f64>>()?;
    let s = a.shape();
    if s[0] == 0 || s[1] == 0 || s[2] != 2 {
        return Err(error("grid coordinates require (H,W,2), H/W >=1"));
    }
    let n = s[0]
        .checked_mul(s[1])
        .ok_or_else(|| error("grid shape overflow"))?;
    let mut points = Vec::new();
    points
        .try_reserve_exact(n)
        .map_err(|_| PyMemoryError::new_err("grid coordinates allocation"))?;
    let view = a.as_array();
    for row in 0..s[0] {
        for column in 0..s[1] {
            let p = [view[[row, column, 0]], view[[row, column, 1]]];
            if p.iter().any(|v| !v.is_finite()) {
                return Err(error("nonfinite grid coordinate"));
            }
            points.push(p);
        }
    }
    Ok(Coordinates {
        height: s[0],
        width: s[1],
        points,
    })
}
fn validate_count(n: usize, cells: usize) -> PyResult<()> {
    if n != 0 && n != 1 && n != cells {
        return Err(error("grid colors require 0/1/cell count"));
    }
    Ok(())
}
fn copy_colors(value: &Bound<'_, PyAny>, cells: usize) -> PyResult<Vec<[u8; 4]>> {
    if value.hasattr("mask")? {
        return Err(PyTypeError::new_err("grid colors require unmasked ndarray"));
    }
    let a = value.extract::<PyReadonlyArray2<'_, f64>>()?;
    let s = a.shape();
    if s[1] != 4 {
        return Err(error("grid colors require (N,4)"));
    }
    validate_count(s[0], cells)?;
    let mut colors = Vec::new();
    colors
        .try_reserve_exact(s[0])
        .map_err(|_| PyMemoryError::new_err("grid colors allocation"))?;
    for row in a.as_array().outer_iter() {
        let c = [row[0], row[1], row[2], row[3]];
        if c.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
            return Err(error("grid RGBA requires finite channels in [0,1]"));
        }
        colors.push(c.map(|v| (v * 255.).round_ties_even() as u8));
    }
    Ok(colors)
}
