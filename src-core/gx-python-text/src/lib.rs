//! Owned Python Unicode transport, including unpaired surrogate code points.
//! Calendar, locale and presentation policy belong to independent callers.
mod ffi;
use pyo3::{prelude::*, types::PyString};

/// Copy Python str storage without UTF encoders or user text hooks.
/// The returned code points are owned; no interpreter memory borrow escapes.
pub fn code_points(text: &Bound<'_, PyString>) -> PyResult<Vec<u32>> {
    ffi::code_points(text)
}

/// Construct a builtin Python str from checked code points, preserving surrogates.
/// Values beyond U+10FFFF are rejected before the CPython allocation call.
pub fn from_code_points<'py>(py: Python<'py>, text: &[u32]) -> PyResult<Bound<'py, PyString>> {
    ffi::from_code_points(py, text)
}

#[cfg(test)]
mod tests;
