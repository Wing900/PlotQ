//! CPU-only Python protocol primitives.
use matplotlib_gx_core::model::figure::ViewId;
use pyo3::{exceptions::PyValueError, prelude::*, types::PyDict};
pub(crate) fn value(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
pub(crate) fn required<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)?
        .ok_or_else(|| value(format!("missing {key}")))
}
pub(crate) fn view_id(value_: &Bound<'_, PyAny>) -> PyResult<ViewId> {
    let (owner, slot, generation) = value_.extract()?;
    Ok(ViewId {
        owner,
        slot,
        generation,
    })
}
pub(crate) fn id_tuple(id: ViewId) -> (u64, u32, u64) {
    (id.owner, id.slot, id.generation)
}
