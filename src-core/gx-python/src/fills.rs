//! Rust-owned official polygon paths; construction never initializes a GPU.
pub(crate) mod render_grid;
pub(crate) mod render_paths;
pub(crate) mod render_quiver;
use matplotlib_gx_core::render::primitives::fill::{FillHandle, FillMesh, FillScene, FillStyle};
use numpy::{PyReadonlyArray2, PyUntypedArrayMethods};
use pyo3::{
    exceptions::{PyKeyError, PyMemoryError, PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyList},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
fn error(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
struct Entry {
    handles: Vec<FillHandle>,
    revision: u64,
    color: [u8; 4],
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct FillSession {
    pub(crate) scene: FillScene,
    pub(crate) owner: Arc<()>,
    entries: HashMap<u64, Entry>,
    // Bulk cell styles have a separate native authority; legacy uniform/path
    // setters must reject their collection identities before any mutation.
    bulk_entries: HashSet<u64>,
    next_id: u64,
    closed: bool,
    accepted_data_bytes: u64,
}
#[pymethods]
impl FillSession {
    fn create_quiver(
        &mut self, lines: &mut crate::bindings::LineSession,
        source: &Bound<'_, PyDict>, params: &Bound<'_, PyDict>, appearance: &Bound<'_, PyDict>,
    ) -> PyResult<render_quiver::RenderQuiver> {
        render_quiver::RenderQuiver::create(self, lines, source, params, appearance)
    }

    #[new]
    fn new() -> Self {
        Self {
            scene: FillScene::new(),
            owner: Arc::new(()),
            entries: HashMap::new(),
            bulk_entries: HashSet::new(),
            next_id: 1,
            closed: false,
            accepted_data_bytes: 0,
        }
    }
    #[pyo3(signature = (paths, color, *, allow_collapsed=false))]
    fn create_collection(
        &mut self,
        paths: &Bound<'_, PyList>,
        color: [u8; 4],
        allow_collapsed: bool,
    ) -> PyResult<u64> {
        self.require_open()?;
        let next = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| error("fill ID overflow"))?;
        let (meshes, bytes) = meshes(paths, allow_collapsed)?;
        let accepted = self
            .accepted_data_bytes
            .checked_add(bytes)
            .ok_or_else(|| error("fill byte overflow"))?;
        self.entries
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err("fill map allocation failed"))?;
        let handles = self.insert_meshes(meshes, color)?;
        let id = self.next_id;
        self.entries.insert(
            id,
            Entry {
                handles,
                revision: 0,
                color,
            },
        );
        self.next_id = next;
        self.accepted_data_bytes = accepted;
        Ok(id)
    }
    #[pyo3(signature = (id, expected_revision, paths, *, allow_collapsed=false))]
    fn set_paths<'py>(
        &mut self,
        py: Python<'py>,
        id: u64,
        expected_revision: u64,
        paths: &Bound<'py, PyList>,
        allow_collapsed: bool,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(id, expected_revision)?;
        if self.bulk_entries.contains(&id) {
            return Err(error("bulk grid geometry requires RenderGrid"));
        }
        let revision = entry
            .revision
            .checked_add(1)
            .ok_or_else(|| error("fill revision overflow"))?;
        let color = entry.color;
        let (meshes, bytes) = meshes(paths, allow_collapsed)?;
        let accepted = self
            .accepted_data_bytes
            .checked_add(bytes)
            .ok_or_else(|| error("fill byte overflow"))?;
        let handles = self.insert_meshes(meshes, color)?;
        let old = self
            .entries
            .insert(
                id,
                Entry {
                    handles,
                    revision,
                    color,
                },
            )
            .ok_or_else(|| error("fill identity disappeared"))?;
        for h in old.handles {
            self.scene.remove(h).map_err(error)?;
        }
        self.accepted_data_bytes = accepted;
        self.info(py, id)
    }
    fn set_color<'py>(
        &mut self,
        py: Python<'py>,
        id: u64,
        expected_revision: u64,
        color: [u8; 4],
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(id, expected_revision)?;
        if self.bulk_entries.contains(&id) {
            return Err(error("bulk grid appearance requires RenderGrid"));
        }
        if entry.color != color {
            let revision = entry
                .revision
                .checked_add(1)
                .ok_or_else(|| error("fill revision overflow"))?;
            for &h in &entry.handles {
                self.scene.style(h).map_err(error)?;
            }
            let handles = &self
                .entries
                .get(&id)
                .ok_or_else(|| error("fill identity disappeared"))?
                .handles;
            for &h in handles {
                self.scene
                    .set_style(h, FillStyle { color, clip: None })
                    .map_err(error)?;
            }
            let entry = self
                .entries
                .get_mut(&id)
                .ok_or_else(|| error("fill identity disappeared"))?;
            entry.color = color;
            entry.revision = revision;
        }
        self.info(py, id)
    }
    fn info<'py>(&self, py: Python<'py>, id: u64) -> PyResult<Bound<'py, PyDict>> {
        let e = self.entry(id)?;
        let d = PyDict::new(py);
        d.set_item("id", id)?;
        d.set_item("revision", e.revision)?;
        d.set_item("path_count", e.handles.len())?;
        Ok(d)
    }
    fn remove_collection(&mut self, id: u64) -> PyResult<bool> {
        self.require_open()?;
        let Some(entry) = self.entries.remove(&id) else {
            return Ok(false);
        };
        self.bulk_entries.remove(&id);
        for h in entry.handles {
            self.scene.remove(h).map_err(error)?;
        }
        Ok(true)
    }
    fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            self.entries.clear();
            self.bulk_entries = HashSet::new();
            self.scene = FillScene::new();
        }
    }
    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("closed", self.closed)?;
        d.set_item("live_collections", self.entries.len())?;
        d.set_item(
            "live_paths",
            self.entries
                .values()
                .map(|e| e.handles.len())
                .sum::<usize>(),
        )?;
        d.set_item("accepted_data_bytes", self.accepted_data_bytes)?;
        Ok(d)
    }
}
impl FillSession {
    pub(crate) fn require_open(&self) -> PyResult<()> {
        if self.closed {
            Err(PyRuntimeError::new_err("fill session closed"))
        } else {
            Ok(())
        }
    }
    pub(crate) fn handles(&self, id: u64) -> PyResult<&[FillHandle]> {
        Ok(&self.entry(id)?.handles)
    }
    fn entry(&self, id: u64) -> PyResult<&Entry> {
        self.require_open()?;
        self.entries.get(&id).ok_or_else(|| PyKeyError::new_err(id))
    }
    fn checked(&self, id: u64, revision: u64) -> PyResult<&Entry> {
        let entry = self.entry(id)?;
        if entry.revision != revision {
            return Err(error("fill revision conflict"));
        }
        Ok(entry)
    }
    fn insert_meshes(
        &mut self,
        meshes: Vec<FillMesh>,
        color: [u8; 4],
    ) -> PyResult<Vec<FillHandle>> {
        let mut handles = Vec::new();
        handles
            .try_reserve_exact(meshes.len())
            .map_err(|_| PyMemoryError::new_err("fill handles allocation failed"))?;
        for mesh in meshes {
            match self.scene.insert(mesh, FillStyle { color, clip: None }) {
                Ok(h) => handles.push(h),
                Err(e) => {
                    for h in handles {
                        self.scene.remove(h).map_err(error)?;
                    }
                    return Err(error(e));
                }
            }
        }
        Ok(handles)
    }
}
fn meshes(paths: &Bound<'_, PyList>, allow_collapsed: bool) -> PyResult<(Vec<FillMesh>, u64)> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(paths.len())
        .map_err(|_| PyMemoryError::new_err("fill meshes allocation failed"))?;
    let mut bytes = 0_u64;
    for path in paths.iter() {
        if path.hasattr("mask")? {
            return Err(PyTypeError::new_err("fill requires unmasked ndarray"));
        }
        let array = path.extract::<PyReadonlyArray2<'_, f64>>()?;
        let shape = array.shape();
        if shape[1] != 2 {
            return Err(error("fill path requires (N,2)"));
        }
        let length = shape[0]
            .checked_mul(16)
            .ok_or_else(|| error("fill byte overflow"))?;
        bytes = bytes
            .checked_add(u64::try_from(length).map_err(error)?)
            .ok_or_else(|| error("fill byte overflow"))?;
        let mut points = Vec::new();
        points
            .try_reserve_exact(shape[0])
            .map_err(|_| PyMemoryError::new_err("fill points allocation failed"))?;
        for row in array.as_array().outer_iter() {
            points.push([row[0], row[1]]);
        }
        // A zero-width/height interval has no filled area. Only this explicit
        // FillBetween profile opts in; general polygons remain strict. Finite
        // coordinates are required so invalid data cannot disappear silently.
        let collapsed = allow_collapsed
            && points.iter().flatten().all(|v| v.is_finite())
            && points.first().is_some_and(|first| {
                points.iter().all(|p| p[0] == first[0]) || points.iter().all(|p| p[1] == first[1])
            });
        if !collapsed {
            result.push(FillMesh::polygon(&points).map_err(error)?);
        }
    }
    Ok((result, bytes))
}
