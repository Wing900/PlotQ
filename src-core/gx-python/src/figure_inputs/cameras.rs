//! Camera input transport. Numerical solving consumes the resulting native snapshot.
use crate::{
    camera_protocol,
    figure_session::SharedFigure,
    protocol::{required, value, view_id},
};
#[cfg(feature = "render")]
use matplotlib_gx_core::model::figure::{FigureSnapshot, declarations::Declaration};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};

pub(crate) fn update(
    session: &SharedFigure,
    expected: u64,
    declarations: &Bound<'_, PyList>,
) -> PyResult<u64> {
    if declarations.len() > crate::figure_session::MAX_VIEWS {
        return Err(value("camera input budget exceeded"));
    }
    let mut updates = Vec::new();
    updates.try_reserve(declarations.len()).map_err(value)?;
    for item in declarations.iter() {
        let item = item.cast_into::<PyDict>()?;
        let id = view_id(&required(&item, "view")?)?;
        let camera = required(&item, "camera")?.cast_into::<PyDict>()?;
        updates.push((id, camera_protocol::camera_input(&camera)?));
    }
    let mut state = session
        .try_borrow_mut()
        .map_err(|_| value("Figure session already borrowed"))?;
    state.ensure_open()?;
    let revision = state.inputs.revision();
    if revision.value() != expected {
        return Err(value("stale Figure input revision"));
    }
    Ok(state
        .inputs
        .update_cameras(revision, updates)
        .map_err(value)?
        .value())
}

#[cfg(feature = "render")]
pub(crate) fn capture(
    session: &SharedFigure,
    views: &Bound<'_, PyList>,
    snapshot: FigureSnapshot<Declaration>,
    max_items: usize,
) -> PyResult<FigureSnapshot<Declaration>> {
    let mut updates = Vec::new();
    updates.try_reserve(views.len()).map_err(value)?;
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
            let camera = required(&scene, "camera")?.cast_into::<PyDict>()?;
            updates.push((id, camera_protocol::camera_input(&camera)?));
        }
    }
    if updates.is_empty() {
        return Ok(snapshot);
    }
    // Parsing invokes Python conversions before the exclusive native borrow.
    // A reentrant input mutation invalidates the expected stamp atomically.
    let mut state = session
        .try_borrow_mut()
        .map_err(|_| value("Figure session already borrowed"))?;
    state.ensure_open()?;
    let revision = state
        .inputs
        .update_cameras(snapshot.revision(), updates)
        .map_err(value)?;
    if revision == snapshot.revision() {
        Ok(snapshot)
    } else {
        state.inputs.snapshot().map_err(value)
    }
}
