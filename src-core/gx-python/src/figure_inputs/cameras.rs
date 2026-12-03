//! Camera input transport. Numerical solving consumes the resulting native snapshot.
use crate::{
    camera_protocol,
    figure_session::SharedFigure,
    protocol::{required, value, view_id},
};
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
