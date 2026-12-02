//! Lazy compatibility Path objects; frame submission never calls this adapter.
use super::*;
use numpy::PyArray2;
use pyo3::{
    exceptions::PyIndexError,
    types::{PyList, PySlice, PySliceMethods},
};
use std::collections::HashMap;

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct QuiverPaths {
    geometry: Arc<QuiverGeometry>,
    source: Arc<Source>,
    cache: HashMap<usize, Py<PyAny>>,
    materialized: Option<Py<PyList>>,
}
impl QuiverPaths {
    pub(super) fn new(geometry: Arc<QuiverGeometry>, source: Arc<Source>) -> PyResult<Self> {
        Ok(Self {
            geometry,
            source,
            cache: HashMap::new(),
            materialized: None,
        })
    }
    pub(super) fn materialize(&mut self, py: Python<'_>) -> PyResult<Py<PyList>> {
        if let Some(paths) = &self.materialized {
            return Ok(paths.clone_ref(py));
        }
        let paths = PyList::empty(py);
        for index in 0..self.geometry.arrows.len() {
            paths.append(self.path(py, index as isize)?)?;
        }
        let paths = paths.unbind();
        self.materialized = Some(paths.clone_ref(py));
        Ok(paths)
    }
    fn path(&mut self, py: Python<'_>, index: isize) -> PyResult<Py<PyAny>> {
        let n = self.geometry.arrows.len() as isize;
        let index = if index < 0 { n + index } else { index };
        if !(0..n).contains(&index) {
            return Err(PyIndexError::new_err("quiver path index"));
        }
        let i = index as usize;
        if let Some(path) = self.cache.get(&i) {
            return Ok(path.clone_ref(py));
        }
        let source = &self.source;
        let u = source.u[if source.u.len() == 1 { 0 } else { i }];
        let v = source.v[if source.v.len() == 1 { 0 } else { i }];
        let masked = source.mask[if source.mask.len() == 1 { 0 } else { i }]
            || !u.is_finite()
            || !v.is_finite();
        let vertices = if masked {
            [[f64::NAN; 2]; 8]
        } else {
            self.geometry.arrows[i].vertices
        };
        let array = PyArray2::from_vec2(py, &vertices.map(Vec::from)).map_err(error)?;
        let path = py
            .import("matplotlib.path")?
            .getattr("Path")?
            .call1((array,))?
            .unbind();
        self.cache
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err("quiver query cache"))?;
        self.cache.insert(i, path.clone_ref(py));
        Ok(path)
    }
}
#[pymethods]
impl QuiverPaths {
    fn __len__(&self) -> usize {
        self.geometry.arrows.len()
    }
    fn __getitem__(&mut self, py: Python<'_>, key: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        if let Ok(index) = key.extract::<isize>() {
            return self.path(py, index);
        }
        let slice = key
            .cast::<PySlice>()?
            .indices(self.geometry.arrows.len() as isize)?;
        let list = PyList::empty(py);
        let mut index = slice.start;
        for _ in 0..slice.slicelength {
            list.append(self.path(py, index)?)?;
            index += slice.step;
        }
        Ok(list.into_any().unbind())
    }
}
