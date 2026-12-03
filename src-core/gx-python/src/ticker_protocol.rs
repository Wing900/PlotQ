//! Stateless builtin ticker queries, including tickers without an attached Axis.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::axis::{
    AxisRange, CategoryError, CategoryKey, CategoryLookup, TickBudget, category_round_integer,
};
use pyo3::{
    exceptions::{PyOverflowError, PyValueError},
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt},
};

/// Query a builtin ticker without creating a Figure or owning mutable state.
#[pyfunction]
pub(crate) fn ticker_query<'py>(
    py: Python<'py>,
    declaration: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyDict>> {
    let operation: String = required(declaration, "operation")?.extract()?;
    if operation == "scalar_stage" {
        return crate::formatter_protocol::query(declaration);
    }
    if operation == "locator_prepare" {
        return crate::ticker_locator::prepare(declaration);
    }
    if operation == "locator_raw" {
        return crate::ticker_locator::raw(declaration);
    }
    if operation == "locator_linear" {
        return crate::ticker_locator::linear(declaration);
    }
    if operation == "locator_fixed_complex" {
        return crate::ticker_locator::fixed_complex(declaration);
    }
    if operation == "category" {
        let source = required(declaration, "mapping")?.cast_into::<PyDict>()?;
        let mapping = source
            .iter()
            .map(|(key, label)| {
                let key = if let Some(integer) = integer_identity(&key)? {
                    CategoryKey::Integer(integer)
                } else if float_identity(&key) {
                    CategoryKey::Float(key.extract()?)
                } else {
                    CategoryKey::Other
                };
                Ok((key, label.extract::<String>()?))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let extension_keys = mapping
            .iter()
            .any(|(key, _)| matches!(key, CategoryKey::Other));
        let lookup = CategoryLookup::new(&mapping);
        let values = required(declaration, "values")?;
        let labels = values
            .try_iter()?
            .map(|v| {
                let v = v?;
                let integer = if let Some(integer) = integer_identity(&v)? {
                    integer
                } else if float_identity(&v) {
                    category_round_integer(v.extract()?).map_err(category_error)?
                } else {
                    // Explicit user numeric protocols retain their own __round__.
                    let rounded = py.import("builtins")?.getattr("round")?.call1((&v,))?;
                    return source
                        .get_item(rounded)?
                        .map(|label| label.extract())
                        .transpose()
                        .map(|label| label.unwrap_or_default());
                };
                if extension_keys {
                    // A custom mapping key owns equality/hash; numeric keys use the
                    // native lookup below, with no Python per-tick numeric solver.
                    let key = py.import("builtins")?.getattr("int")?.call1((&integer,))?;
                    return source
                        .get_item(key)?
                        .map(|label| label.extract())
                        .transpose()
                        .map(|label| label.unwrap_or_default());
                }
                Ok(lookup.integer_label(&integer))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let output = PyDict::new(py);
        output.set_item("labels", labels)?;
        return Ok(output);
    }
    if operation == "locate" {
        return crate::axis_protocol::query(py, declaration);
    }
    let formatter = required(declaration, "formatter")?.cast_into::<PyDict>()?;
    let locations: Vec<f64> = declaration
        .get_item("locations")?
        .map(|v| v.extract())
        .transpose()?
        .unwrap_or_default();
    let view: (f64, f64) = declaration
        .get_item("view")?
        .map(|v| v.extract())
        .transpose()?
        .unwrap_or((0.0, 1.0));
    let (labels, offset, state) = crate::axis_protocol::format(
        &formatter,
        &locations,
        None,
        AxisRange::new(view.0, view.1).map_err(value)?,
        TickBudget::default(),
    )?;
    let output = PyDict::new(py);
    output.set_item("labels", labels)?;
    output.set_item("offset", offset)?;
    output.set_item("formatter_state", state)?;
    Ok(output)
}

fn integer_identity(value: &Bound<'_, PyAny>) -> PyResult<Option<String>> {
    if value.is_instance_of::<PyBool>() {
        return Ok(Some(
            if value.extract::<bool>()? { "1" } else { "0" }.to_owned(),
        ));
    }
    let integer = value.is_exact_instance_of::<PyInt>()
        || value
            .getattr("dtype")
            .ok()
            .and_then(|dtype| dtype.getattr("kind").ok())
            .and_then(|kind| kind.extract::<String>().ok())
            .is_some_and(|kind| kind == "i" || kind == "u");
    Ok(if integer {
        Some(value.str()?.to_string())
    } else {
        None
    })
}

fn float_identity(value: &Bound<'_, PyAny>) -> bool {
    value.is_exact_instance_of::<PyFloat>()
        || value
            .getattr("dtype")
            .ok()
            .and_then(|dtype| dtype.getattr("kind").ok())
            .and_then(|kind| kind.extract::<String>().ok())
            .is_some_and(|kind| kind == "f")
}

fn category_error(error: CategoryError) -> PyErr {
    match error {
        CategoryError::Nan => PyValueError::new_err("cannot convert float NaN to integer"),
        CategoryError::Infinite => {
            PyOverflowError::new_err("cannot convert float infinity to integer")
        }
    }
}
