//! Object-unary declaration failures before entering a numeric storage loop.
//!
//! Callable object loops require a separate source-policy/FENV transaction.
//! This boundary handles exact immutable builtin scalar objects with no method;
//! it does not execute callbacks or select a fallback numeric implementation.
use pyo3::{
    exceptions::PyTypeError,
    prelude::*,
    types::{PyBool, PyFloat, PyInt, PyString},
};

pub(crate) fn scalar_method_failure(
    py: Python<'_>,
    data: &Bound<'_, PyAny>,
    operation: &str,
) -> PyResult<()> {
    if data.getattr("dtype")?.getattr("kind")?.extract::<char>()? != 'O'
        || !data.getattr("shape")?.extract::<Vec<usize>>()?.is_empty()
    {
        return Ok(());
    }
    let value = py
        .import("numpy")?
        .getattr("ndarray")?
        .getattr("item")?
        .call1((data,))?;
    let kind = value.get_type();
    if !(kind.is(py.get_type::<PyInt>())
        || kind.is(py.get_type::<PyFloat>())
        || kind.is(py.get_type::<PyBool>())
        || kind.is(py.get_type::<PyString>())
        || value.is_none())
    {
        return Ok(());
    }
    if let Err(cause) = value.getattr(operation) {
        let error = PyTypeError::new_err(format!(
            "loop of ufunc does not support argument 0 of type {} which has no callable {operation} method",
            kind.name()?
        ));
        error.set_cause(py, Some(cause));
        return Err(error);
    }
    Ok(())
}
