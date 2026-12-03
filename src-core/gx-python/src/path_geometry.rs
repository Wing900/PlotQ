//! Path command transport and CPU classification; no renderer ownership.
use matplotlib_gx_core::geometry::path_codes::{self, Classification};
use numpy::PyReadonlyArray1;
use pyo3::prelude::*;

fn classify(source: Option<PyReadonlyArray1<'_, u8>>) -> Classification {
    match source {
        Some(source) => path_codes::classify(source.as_array().iter().copied()),
        None => path_codes::classify([]),
    }
}

#[pyfunction]
pub(crate) fn path_requires_coded(source: Option<PyReadonlyArray1<'_, u8>>) -> bool {
    classify(source).requires_coded
}

#[pyfunction]
pub(crate) fn path_linear_closed(source: Option<PyReadonlyArray1<'_, u8>>) -> Option<bool> {
    classify(source).linear_closed
}
