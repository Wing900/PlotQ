//! Resident native vector-field ownership on the existing fill/line authorities.
mod decode;
mod queries;

use super::{FillSession, error, render_paths::RenderPath};
use crate::bindings::LineSession;
use decode::{Appearance, Params, Source};
use matplotlib_gx_core::{geometry::quiver::*, render::primitives::fill::OwnedPath};
use pyo3::{
    exceptions::{PyMemoryError, PyRuntimeError},
    prelude::*,
    types::PyDict,
};
use std::sync::Arc;

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct RenderQuiver {
    source: Arc<Source>,
    params: Params,
    appearance: Appearance,
    geometry: Arc<QuiverGeometry>,
    paths: Vec<RenderPath>,
    path_query: Option<Py<queries::QuiverPaths>>,
    fill_owner: Arc<()>,
    line_owner: Arc<()>,
    solves: u64,
    closed: bool,
}

impl RenderQuiver {
    pub(super) fn create(
        fills: &mut FillSession,
        lines: &mut LineSession,
        source: &Bound<'_, PyDict>,
        params: &Bound<'_, PyDict>,
        appearance: &Bound<'_, PyDict>,
    ) -> PyResult<Self> {
        fills.require_open()?;
        if lines.store.stats().closed {
            return Err(PyRuntimeError::new_err("line session closed"));
        }
        let source = Arc::new(Source::read(source)?);
        let params = Params::read(params)?;
        let appearance = Appearance::read(appearance)?;
        let geometry = Arc::new(source.solve(params)?);
        let paths = build_paths(fills, lines, &geometry, &appearance)?;
        Ok(Self {
            source,
            params,
            appearance,
            geometry,
            paths,
            path_query: None,
            fill_owner: fills.owner.clone(),
            line_owner: lines.owner.clone(),
            solves: 1,
            closed: false,
        })
    }
    fn check(&self, fills: &FillSession, lines: &LineSession) -> PyResult<()> {
        if self.closed {
            return Err(PyRuntimeError::new_err("quiver closed"));
        }
        if !Arc::ptr_eq(&self.fill_owner, &fills.owner)
            || !Arc::ptr_eq(&self.line_owner, &lines.owner)
        {
            return Err(error("foreign quiver sessions"));
        }
        fills.require_open()?;
        if lines.store.stats().closed {
            return Err(PyRuntimeError::new_err("line session closed"));
        }
        Ok(())
    }
}

#[pymethods]
impl RenderQuiver {
    #[pyo3(signature=(fills,lines,source=None,params=None,appearance=None))]
    fn sync(
        &mut self,
        py: Python<'_>,
        fills: &mut FillSession,
        lines: &mut LineSession,
        source: Option<&Bound<'_, PyDict>>,
        params: Option<&Bound<'_, PyDict>>,
        appearance: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        self.check(fills, lines)?;
        for path in &self.paths {
            path.preflight(fills, lines)?;
        }
        let source = source.map(Source::read).transpose()?.map(Arc::new);
        let params = params.map(Params::read).transpose()?;
        let appearance = appearance.map(Appearance::read).transpose()?;
        let changed = source.is_some() || params.is_some();
        let next_params = params.unwrap_or(self.params);
        let next_source = source.as_ref().unwrap_or(&self.source);
        let next_appearance = appearance.as_ref().unwrap_or(&self.appearance);
        let geometry = if changed {
            Arc::new(next_source.solve(next_params)?)
        } else {
            self.geometry.clone()
        };
        let solves = self
            .solves
            .checked_add(u64::from(changed))
            .ok_or_else(|| error("quiver solve counter overflow"))?;
        if changed
            || self
                .appearance
                .visibility_changes(next_appearance, &geometry)
        {
            // Build every replacement before retiring any old resource. A late
            // geometry/allocation failure removes only newly staged records.
            let mut replacement = build_paths(fills, lines, &geometry, next_appearance)?;
            for path in &mut self.paths {
                path.close(fills, lines)?;
            }
            std::mem::swap(&mut self.paths, &mut replacement);
        } else if self.appearance != *next_appearance {
            for (i, path) in self.paths.iter_mut().enumerate() {
                let (face, edge, width) = next_appearance.at(i, geometry.arrows[i].visible);
                path.sync(py, fills, lines, [1.0, 1.0], face, edge, width, None, None)?;
            }
        }
        if let Some(source) = source {
            self.source = source;
        }
        if let Some(appearance) = appearance {
            self.appearance = appearance;
        }
        self.params = next_params;
        self.geometry = geometry;
        if changed {
            self.path_query = None;
        }
        self.solves = solves;
        Ok(())
    }
    fn items(&self) -> Vec<(&'static str, u64)> {
        self.paths.iter().flat_map(RenderPath::items).collect()
    }
    fn info<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        let g = &self.geometry;
        d.set_item("scale", g.scale)?;
        d.set_item("width", g.width)?;
        d.set_item("span", self.params.view.axes_size[0] / g.pixels_per_unit)?;
        d.set_item("pixels_per_unit", g.pixels_per_unit)?;
        d.set_item("solves", self.solves)?;
        d.set_item(
            "transform",
            [
                [g.pixels_per_unit, 0.0, 0.0],
                [0.0, g.pixels_per_unit, 0.0],
                [0.0, 0.0, 1.0],
            ],
        )?;
        Ok(d)
    }
    fn paths(&mut self, py: Python<'_>) -> PyResult<Py<queries::QuiverPaths>> {
        if let Some(query) = &self.path_query {
            return Ok(query.clone_ref(py));
        }
        let query = Py::new(
            py,
            queries::QuiverPaths::new(self.geometry.clone(), self.source.clone())?,
        )?;
        self.path_query = Some(query.clone_ref(py));
        Ok(query)
    }
    fn query_materialize_paths(&mut self, py: Python<'_>) -> PyResult<Py<pyo3::types::PyList>> {
        self.paths(py)?.borrow_mut(py).materialize(py)
    }
    fn close(&mut self, fills: &mut FillSession, lines: &mut LineSession) -> PyResult<()> {
        if !Arc::ptr_eq(&self.fill_owner, &fills.owner)
            || !Arc::ptr_eq(&self.line_owner, &lines.owner)
        {
            return Err(error("foreign quiver sessions"));
        }
        if self.closed {
            return Ok(());
        }
        for path in &mut self.paths {
            path.close(fills, lines)?;
        }
        self.paths.clear();
        self.path_query = None;
        self.closed = true;
        self.source = Arc::new(Source::default());
        self.geometry = Arc::new(QuiverGeometry {
            arrows: Vec::new(),
            scale: self.geometry.scale,
            width: self.geometry.width,
            pixels_per_unit: self.geometry.pixels_per_unit,
        });
        Ok(())
    }
}

fn build_paths(
    fills: &mut FillSession,
    lines: &mut LineSession,
    geometry: &QuiverGeometry,
    appearance: &Appearance,
) -> PyResult<Vec<RenderPath>> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(geometry.arrows.len())
        .map_err(|_| PyMemoryError::new_err("quiver path allocation"))?;
    for (i, arrow) in geometry.arrows.iter().enumerate() {
        let (face, edge, width) = appearance.at(i, arrow.visible);
        let source = if arrow.visible {
            let vertices = arrow.vertices.map(|p| {
                [
                    p[0] * geometry.pixels_per_unit + arrow.offset[0],
                    p[1] * geometry.pixels_per_unit + arrow.offset[1],
                ]
            });
            if arrow.dot {
                OwnedPath::new(&vertices[..7], Some(&[1, 2, 2, 2, 2, 2, 79]))
            } else {
                OwnedPath::new(&vertices, None)
            }
        } else {
            OwnedPath::new(&[], None)
        };
        let path = source.map_err(error).and_then(|source| {
            RenderPath::new_owned(fills, lines, source, 0, [1.0, 1.0], face, edge, width)
        });
        match path {
            Ok(path) => result.push(path),
            Err(e) => {
                for path in &mut result {
                    let _ = path.close(fills, lines);
                }
                return Err(e);
            }
        }
    }
    Ok(result)
}
