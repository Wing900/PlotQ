//! Receive immutable scene layout and camera input before frame solving.
use crate::{
    camera_protocol,
    figure_session::SharedFigure,
    protocol::{required, value, view_id},
};
use matplotlib_gx_core::model::figure::{
    FigureSnapshot, ViewId,
    declarations::Declaration,
    scene_inputs::SceneInputUpdate,
    scene_layout::{SceneAxisLabel, SceneLayoutInput, SceneViewport},
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use std::{collections::HashMap, sync::Arc};

/// Transient commands from the accepted scene adapter and the compiled FramePlan.
#[derive(Clone, Copy)]
pub(crate) struct SceneCommands {
    pub triad_dirty: bool,
    pub clip: [u32; 4],
}

pub(crate) struct CapturedScenes {
    pub inputs: FigureSnapshot<Declaration>,
    pub commands: HashMap<ViewId, SceneCommands>,
}

fn layout(d: &Bound<'_, PyDict>, target: [u32; 2]) -> PyResult<(SceneLayoutInput, bool)> {
    let Some(viewport) = d.get_item("viewport_input")? else {
        return Ok((
            SceneLayoutInput {
                viewport: SceneViewport::Bounds(required(d, "bounds")?.extract()?),
                enabled: false,
                labels: Arc::from([]),
            },
            false,
        ));
    };
    let viewport = viewport.cast_into::<PyDict>()?;
    let axes = required(&viewport, "axes")?.extract()?;
    let projected = required(&viewport, "projected")?.extract()?;
    // Determine demand without publishing validation errors ahead of the camera
    // solver. Undemanded label values remain unobserved, as in the prior route.
    let on_target = matplotlib_gx_core::solve::camera3d::solve_viewport3d(axes, projected, target)
        .is_ok_and(|v| v.on_target);
    let decoration = required(d, "axes_decorations")?.cast_into::<PyDict>()?;
    let enabled = required(&decoration, "enabled")?.extract()?;
    let dirty = required(&decoration, "dirty")?.extract()?;
    let mut labels = Vec::new();
    let mut seen = [false; 3];
    if enabled && on_target {
        for label in required(&decoration, "labels")?
            .cast_into::<PyList>()?
            .iter()
        {
            let label = label.cast_into::<PyDict>()?;
            let axis: usize = required(&label, "axis")?.extract()?;
            if axis >= 3 || seen[axis] {
                return Err(value("invalid/repeated 3D axis label"));
            }
            seen[axis] = true;
            labels.push(SceneAxisLabel {
                axis,
                text: Arc::from(required(&label, "text")?.extract::<String>()?),
                size: required(&label, "size")?.extract()?,
                color: crate::rendering::rgba(&label)?,
            });
        }
    }
    Ok((
        SceneLayoutInput {
            viewport: SceneViewport::Axes { axes, projected },
            enabled,
            labels: Arc::from(labels),
        },
        dirty,
    ))
}

pub(crate) fn capture(
    session: &SharedFigure,
    views: &Bound<'_, PyList>,
    snapshot: FigureSnapshot<Declaration>,
    max_items: usize,
    target: [u32; 2],
) -> PyResult<CapturedScenes> {
    let mut updates = Vec::new();
    updates.try_reserve(views.len()).map_err(value)?;
    let mut commands = HashMap::new();
    commands.try_reserve(views.len()).map_err(value)?;
    let mut total = 0usize;
    for view in views.iter() {
        let view = view.cast_into::<PyDict>()?;
        let items = required(&view, "items")?.cast_into::<PyList>()?;
        total = total
            .checked_add(items.len())
            .ok_or_else(|| value("item count overflow"))?;
        if total > max_items {
            return Err(value("Figure item budget exceeded"));
        }
        for item in items.iter() {
            let item = item.cast_into::<PyDict>()?;
            if required(&item, "kind")?.extract::<String>()? != "scene3d" {
                continue;
            }
            let id = view_id(&required(&view, "id")?)?;
            if view_id(&required(&item, "view_id")?)? != id {
                return Err(value("foreign scene view reference"));
            }
            let scene = required(&item, "scene")?.cast_into::<PyDict>()?;
            let camera =
                camera_protocol::camera_input(&required(&scene, "camera")?.cast_into::<PyDict>()?)?;
            let (layout, dirty) = layout(&scene, target)?;
            updates.push(SceneInputUpdate {
                id,
                camera: Some(camera),
                layout: Some(Arc::new(layout)),
            });
            commands.insert(
                id,
                SceneCommands {
                    triad_dirty: dirty,
                    clip: [0; 4],
                },
            );
        }
    }
    if updates.is_empty() {
        return Ok(CapturedScenes {
            inputs: snapshot,
            commands,
        });
    }
    let mut state = session
        .try_borrow_mut()
        .map_err(|_| value("Figure session already borrowed"))?;
    state.ensure_open()?;
    let revision = state
        .inputs
        .update_scene_inputs(snapshot.revision(), updates.into_iter())
        .map_err(value)?;
    let inputs = if revision == snapshot.revision() {
        snapshot
    } else {
        state.inputs.snapshot().map_err(value)?
    };
    Ok(CapturedScenes { inputs, commands })
}
