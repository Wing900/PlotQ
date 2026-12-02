//! Retained coded paths share the existing FillScene and LineStore authorities.
use super::{Entry, FillSession, error};
use crate::bindings::LineSession;
use matplotlib_gx_core::{
    model::LineStyle,
    render::primitives::fill::{FillMesh, FlattenedPath, OwnedPath},
};
use numpy::{PyReadonlyArray1, PyReadonlyArray2, PyUntypedArrayMethods};
use pyo3::{
    exceptions::{PyMemoryError, PyRuntimeError, PyTypeError},
    prelude::*,
    types::PyDict,
};
use std::sync::Arc;

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct RenderPath {
    source: OwnedPath,
    flat: FlattenedPath,
    scale: [f64; 2],
    fill_id: u64,
    fill_revision: u64,
    line: Option<(u64, u64)>,
    line_geometry_stale: bool,
    fill_owner: Arc<()>,
    line_owner: Arc<()>,
    face: [u8; 4],
    edge: [f64; 4],
    width: f64,
    rebuilds: u64,
    closed: bool,
}
#[pymethods]
impl RenderPath {
    #[new]
    #[pyo3(signature=(fills,lines,vertices,codes,scale,face,edge,width_points))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        fills: &mut FillSession,
        lines: &mut LineSession,
        vertices: &Bound<'_, PyAny>,
        codes: Option<&Bound<'_, PyAny>>,
        scale: [f64; 2],
        face: [u8; 4],
        edge: [f64; 4],
        width_points: f64,
    ) -> PyResult<Self> {
        fills.require_open()?;
        if lines.store.stats().closed {
            return Err(PyRuntimeError::new_err("line session closed"));
        }
        let (source, bytes) = copy_source(vertices, codes)?;
        Self::new_owned(fills, lines, source, bytes, scale, face, edge, width_points)
    }

    #[pyo3(signature=(fills,lines,scale,face,edge,width_points,vertices=None,codes=None))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sync(
        &mut self,
        py: Python<'_>,
        fills: &mut FillSession,
        lines: &mut LineSession,
        scale: [f64; 2],
        face: [u8; 4],
        edge: [f64; 4],
        width_points: f64,
        vertices: Option<&Bound<'_, PyAny>>,
        codes: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        self.check(fills, lines)?;
        fills.checked(self.fill_id, self.fill_revision)?;
        if let Some((id, revision)) = self.line {
            lines
                .store
                .preflight_update(id, revision, None, None)
                .map_err(error)?;
        }
        let style = style(edge, width_points)?;
        if scale.iter().any(|v| !v.is_finite() || *v == 0.) {
            return Err(error("path scale must be finite and nonzero"));
        }
        if vertices.is_none() && codes.is_some() {
            return Err(error("codes require replacement vertices"));
        }
        let new_source = vertices.map(|p| copy_source(p, codes)).transpose()?;
        let geometry = new_source.is_some()
            || scale[0].abs() > self.scale[0]
            || scale[1].abs() > self.scale[1];
        let new_flat = if geometry {
            Some(
                new_source
                    .as_ref()
                    .map_or(&self.source, |p| &p.0)
                    .flatten(scale, 0.1)
                    .map_err(error)?,
            )
        } else {
            None
        };
        let flat = new_flat.as_ref().unwrap_or(&self.flat);
        let replace = geometry || (face[3] > 0) != (self.face[3] > 0);
        let meshes = if replace {
            Some(mesh(flat, face)?)
        } else {
            None
        };
        let source_bytes = new_source.as_ref().map_or(0, |p| p.1);
        fills
            .accepted_data_bytes
            .checked_add(source_bytes)
            .ok_or_else(|| error("path byte overflow"))?;
        let rebuilds = self
            .rebuilds
            .checked_add(u64::from(geometry))
            .ok_or_else(|| error("path rebuild overflow"))?;
        let outline = if visible(edge, width_points)
            && (geometry || self.line.is_none() || self.line_geometry_stale)
        {
            Some(flat.outline_points().map_err(error)?)
        } else {
            None
        };
        let mut created = None;
        if let Some((id, revision)) = self.line {
            if visible(edge, width_points) {
                lines
                    .store
                    .preflight_update(id, revision, outline.as_ref().map(Vec::len), Some(style))
                    .map_err(error)?;
            }
        } else if let Some(points) = outline.as_ref() {
            lines
                .store
                .preflight_create(points.len(), style)
                .map_err(error)?;
        }
        // Fully prepare geometry/styles and preflight revisions before publishing.
        let mut outline = outline;
        if self.line.is_none()
            && let Some(points) = outline.take()
        {
            created = Some((lines.store.create(points, style).map_err(error)?, 0));
        }
        let result = if let Some(meshes) = meshes {
            fills.replace_owned(self.fill_id, self.fill_revision, meshes, face, source_bytes)
        } else {
            fills
                .set_color(py, self.fill_id, self.fill_revision, face)
                .map(|_| ())
        };
        if let Err(e) = result {
            if let Some((id, _)) = created {
                let _ = lines.store.remove(id);
            }
            return Err(e);
        }
        if let Some((id, revision)) = self.line {
            if visible(edge, width_points) {
                let r = lines
                    .store
                    .update(id, revision, outline, Some(style))
                    .map_err(error)?;
                self.line = Some((id, r.commit.value()));
            }
        } else {
            self.line = created;
        }
        self.fill_revision = fills.entry(self.fill_id)?.revision;
        if let Some((source, _)) = new_source {
            self.source = source;
        }
        if let Some(flat) = new_flat {
            self.flat = flat;
            self.scale = scale.map(f64::abs);
        }
        self.line_geometry_stale =
            !visible(edge, width_points) && (geometry || self.line_geometry_stale);
        self.face = face;
        self.edge = edge;
        self.width = width_points;
        self.rebuilds = rebuilds;
        Ok(())
    }
    fn info<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("id", self.fill_id)?;
        d.set_item("revision", self.fill_revision)?;
        d.set_item(
            "line_id",
            if visible(self.edge, self.width) {
                self.line.map(|p| p.0)
            } else {
                None
            },
        )?;
        d.set_item("fill_visible", self.face[3] > 0)?;
        d.set_item("rebuilds", self.rebuilds)?;
        d.set_item("closed", self.closed)?;
        Ok(d)
    }
    pub(super) fn close(
        &mut self,
        fills: &mut FillSession,
        lines: &mut LineSession,
    ) -> PyResult<()> {
        if !Arc::ptr_eq(&self.fill_owner, &fills.owner)
            || !Arc::ptr_eq(&self.line_owner, &lines.owner)
        {
            return Err(error("foreign coded-path session"));
        }
        if self.closed {
            return Ok(());
        }
        if !lines.store.stats().closed
            && let Some((id, _)) = self.line
        {
            lines.store.remove(id).map_err(error)?;
        }
        if !fills.closed {
            fills.remove_collection(self.fill_id)?;
        }
        self.closed = true;
        self.line = None;
        self.flat.rings.clear();
        self.source = OwnedPath::new(&[], None).map_err(error)?;
        Ok(())
    }
}
impl RenderPath {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_owned(
        fills: &mut FillSession,
        lines: &mut LineSession,
        source: OwnedPath,
        bytes: u64,
        scale: [f64; 2],
        face: [u8; 4],
        edge: [f64; 4],
        width_points: f64,
    ) -> PyResult<Self> {
        fills.require_open()?;
        if lines.store.stats().closed {
            return Err(PyRuntimeError::new_err("line session closed"));
        }
        let style = style(edge, width_points)?;
        let flat = source.flatten(scale, 0.1).map_err(error)?;
        let meshes = mesh(&flat, face)?;
        let outline = if visible(edge, width_points) {
            Some(flat.outline_points().map_err(error)?)
        } else {
            None
        };
        if let Some(p) = &outline {
            lines
                .store
                .preflight_create(p.len(), style)
                .map_err(error)?;
        }
        let line = outline
            .map(|p| {
                lines
                    .store
                    .create(p, style)
                    .map(|id| (id, 0))
                    .map_err(error)
            })
            .transpose()?;
        let fill_id = match fills.create_owned(meshes, face, bytes) {
            Ok(id) => id,
            Err(e) => {
                if let Some((id, _)) = line {
                    let _ = lines.store.remove(id);
                }
                return Err(e);
            }
        };
        Ok(Self {
            source,
            flat,
            scale: scale.map(f64::abs),
            fill_id,
            fill_revision: 0,
            line,
            line_geometry_stale: false,
            fill_owner: fills.owner.clone(),
            line_owner: lines.owner.clone(),
            face,
            edge,
            width: width_points,
            rebuilds: 1,
            closed: false,
        })
    }

    pub(super) fn items(&self) -> Vec<(&'static str, u64)> {
        let mut items = Vec::new();
        if self.face[3] > 0 {
            items.push(("fill", self.fill_id));
        }
        if visible(self.edge, self.width)
            && let Some((id, _)) = self.line
        {
            items.push(("line", id));
        }
        items
    }

    pub(super) fn preflight(&self, fills: &FillSession, lines: &LineSession) -> PyResult<()> {
        self.check(fills, lines)?;
        fills.checked(self.fill_id, self.fill_revision)?;
        if let Some((id, revision)) = self.line {
            lines
                .store
                .preflight_update(id, revision, None, None)
                .map_err(error)?;
        }
        Ok(())
    }

    fn check(&self, fills: &FillSession, lines: &LineSession) -> PyResult<()> {
        if self.closed {
            return Err(PyRuntimeError::new_err("coded path closed"));
        }
        if !Arc::ptr_eq(&self.fill_owner, &fills.owner)
            || !Arc::ptr_eq(&self.line_owner, &lines.owner)
        {
            return Err(error("foreign coded-path session"));
        }
        fills.require_open()?;
        if lines.store.stats().closed {
            return Err(PyRuntimeError::new_err("line session closed"));
        }
        Ok(())
    }
}
fn visible(edge: [f64; 4], width: f64) -> bool {
    edge[3] > 0. && width > 0.
}
fn style(edge: [f64; 4], width: f64) -> PyResult<LineStyle> {
    if edge
        .iter()
        .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        || !width.is_finite()
        || width < 0.
    {
        return Err(error("invalid coded-path edge style"));
    }
    Ok(LineStyle {
        color: edge.map(|v| v as f32),
        width_points: width,
        visible: true,
    })
}
fn mesh(flat: &FlattenedPath, face: [u8; 4]) -> PyResult<Vec<FillMesh>> {
    if face[3] == 0 {
        return Ok(Vec::new());
    }
    let mesh = flat.fill_mesh().map_err(error)?;
    Ok(if mesh.triangle_count() > 0 {
        vec![mesh]
    } else {
        Vec::new()
    })
}
fn copy_source(
    vertices: &Bound<'_, PyAny>,
    codes: Option<&Bound<'_, PyAny>>,
) -> PyResult<(OwnedPath, u64)> {
    if vertices.hasattr("mask")? || codes.is_some_and(|c| c.hasattr("mask").unwrap_or(true)) {
        return Err(PyTypeError::new_err("coded path requires unmasked arrays"));
    }
    let array = vertices.extract::<PyReadonlyArray2<'_, f64>>()?;
    if array.shape()[1] != 2 {
        return Err(error("coded path requires (N,2)"));
    }
    let mut points = Vec::new();
    points
        .try_reserve_exact(array.shape()[0])
        .map_err(|_| PyMemoryError::new_err("coded path allocation"))?;
    for row in array.as_array().outer_iter() {
        points.push([row[0], row[1]]);
    }
    let code_array = codes
        .map(|c| c.extract::<PyReadonlyArray1<'_, u8>>())
        .transpose()?;
    let mut owned_codes = Vec::new();
    if let Some(c) = &code_array {
        owned_codes
            .try_reserve_exact(c.len())
            .map_err(|_| PyMemoryError::new_err("path codes allocation"))?;
        owned_codes.extend(c.as_array().iter().copied());
    }
    let bytes = u64::try_from(
        points
            .len()
            .checked_mul(16)
            .and_then(|n| n.checked_add(owned_codes.len()))
            .ok_or_else(|| error("path bytes overflow"))?,
    )
    .map_err(error)?;
    Ok((
        OwnedPath::new(&points, code_array.as_ref().map(|_| owned_codes.as_slice()))
            .map_err(error)?,
        bytes,
    ))
}
impl FillSession {
    pub(super) fn create_owned(
        &mut self,
        meshes: Vec<FillMesh>,
        color: [u8; 4],
        bytes: u64,
    ) -> PyResult<u64> {
        self.require_open()?;
        let next = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| error("fill ID overflow"))?;
        let accepted = self
            .accepted_data_bytes
            .checked_add(bytes)
            .ok_or_else(|| error("fill bytes overflow"))?;
        self.entries
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err("fill map allocation"))?;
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
    pub(super) fn replace_owned(
        &mut self,
        id: u64,
        revision: u64,
        meshes: Vec<FillMesh>,
        color: [u8; 4],
        bytes: u64,
    ) -> PyResult<()> {
        let revision = self
            .checked(id, revision)?
            .revision
            .checked_add(1)
            .ok_or_else(|| error("fill revision overflow"))?;
        let accepted = self
            .accepted_data_bytes
            .checked_add(bytes)
            .ok_or_else(|| error("fill bytes overflow"))?;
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
        Ok(())
    }
}
