//! Solve scene snapshots and adapt native products to one render transaction.
use crate::rendering::FigureRenderer;
use matplotlib_gx_core::{
    model::figure::{Domain, Domains, declarations::Declaration},
    render::backends::scene3d::Scene3dChange,
    solve::camera3d::Camera3dRequest,
};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyList},
};
fn err(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
fn get<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)?
        .ok_or_else(|| err(format!("missing {key}")))
}
pub(crate) struct ParsedScene {
    pub id: matplotlib_gx_core::render::chart::composition::ViewId,
    pub camera: Camera3dRequest,
    pub bounds: [[f64; 2]; 2],
    pub clip: [u32; 4],
    pub changes: Vec<Scene3dChange>,
    pub active: Vec<u64>,
    pub labels: Vec<matplotlib_gx_core::render::primitives::text::resident::OverlayLabel>,
    pub query: crate::scene3d_decorations::CameraQuery3d,
    pub consumed: matplotlib_gx_core::model::figure::Domains,
}
pub(crate) fn parse(
    id: matplotlib_gx_core::model::figure::ViewId,
    inputs: &matplotlib_gx_core::model::figure::FigureSnapshot<
        matplotlib_gx_core::model::figure::declarations::Declaration,
    >,
    commands: &std::collections::HashMap<
        matplotlib_gx_core::model::figure::ViewId,
        crate::figure_inputs::scenes::SceneCommands,
    >,
    target: [u32; 2],
    dpi: f64,
    first_label: u32,
    service: &mut matplotlib_gx_core::text::TextService,
) -> PyResult<ParsedScene> {
    let camera = inputs.camera_input(id).map_err(err)?;
    let request = camera.request;
    let decoration = crate::scene3d_decorations::solve(
        inputs.scene_layout(id).map_err(err)?,
        *commands
            .get(&id)
            .ok_or_else(|| err("missing captured scene commands"))?,
        camera,
        target,
        dpi,
        first_label,
        service,
    )?;
    let bounds = decoration.bounds;
    let clip = decoration.clip;
    let geometry = match inputs.get(id).map(|entry| entry.input()) {
        Some(Declaration::View(view)) => view.scene_geometry.as_ref(),
        _ => None,
    }
    .ok_or_else(|| err("missing owned scene geometry"))?;
    let mut active = geometry.active().to_vec();
    if decoration.axes_enabled {
        active.insert(0, 0);
    }
    let mut changes = Vec::new();
    changes
        .try_reserve(geometry.active().len() + usize::from(decoration.axes_enabled))
        .map_err(err)?;
    for &id in geometry.active() {
        changes.push(Scene3dChange::Input {
            id,
            input: geometry
                .primitive(id)
                .ok_or_else(|| err("missing owned primitive"))?
                .clone(),
        });
    }
    if let Some(triad) = decoration.triad {
        changes.insert(0, triad);
    }
    Ok(ParsedScene {
        id,
        camera: request,
        bounds,
        clip,
        changes,
        active,
        labels: decoration.labels,
        query: decoration.query,
        consumed: decoration
            .consumed
            .union(Domains::one(Domain::Data))
            .union(Domains::one(Domain::Style)),
    })
}
impl FigureRenderer {
    pub(super) fn draw_scene3d_impl<'py>(
        &mut self,
        py: Python<'py>,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        let items = PyList::empty(py);
        let scene = PyDict::new(py);
        scene.set_item("kind", "scene3d")?;
        scene.set_item("scene", description)?;
        items.append(scene)?;
        for entry in get(description, "labels")?.cast_into::<PyList>()?.iter() {
            let label = entry.cast_into::<PyDict>()?.copy()?;
            label.set_item("kind", "text")?;
            label.set_item("ha", "left")?;
            label.set_item("va", "baseline")?;
            label.set_item("angle", 0)?;
            items.append(label)?;
        }
        let wrapped = self.composition.wrap_legacy(
            py,
            &items,
            matplotlib_gx_core::render::chart::composition::ViewKind::Scene3d,
            [self.width, self.height],
            self.background,
            self.dpi,
        )?;
        self.draw_frame_impl(py, None, &wrapped)
    }
}
