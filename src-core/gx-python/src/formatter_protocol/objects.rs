//! Explicit object arithmetic callbacks, orchestrated in native source order.
use pyo3::prelude::*;

/// Float subclasses retain their explicit equality and arithmetic extension hooks.
pub(super) fn float_ideal(input: &Bound<'_, PyAny>) -> PyResult<bool> {
    use matplotlib_gx_core::{numeric::Precision, solve::axis::logit_numeric};
    let py = input.py();
    let operator = py.import("operator")?;
    let decade = |value: &Bound<'_, PyAny>| -> PyResult<bool> {
        let raw: f64 = value.extract()?;
        if !raw.is_finite() {
            return Ok(false);
        }
        if value.eq(0_f64)? {
            return Ok(true);
        }
        let absolute: f64 = operator.call_method1("abs", (value,))?.extract()?;
        Ok(logit_numeric::decade(absolute, Precision::F64))
    };
    if decade(input)? {
        return Ok(true);
    }
    let complement = operator.call_method1("sub", (1_i32, input))?;
    if decade(&complement)? {
        return Ok(true);
    }
    let doubled = operator.call_method1("mul", (2_i32, input))?;
    let raw: f64 = doubled.extract()?;
    let rounded: f64 = if doubled.get_type().is(py.get_type::<pyo3::types::PyFloat>()) {
        if raw.is_nan() {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "cannot convert float NaN to integer",
            ));
        }
        if raw.is_infinite() {
            return Err(pyo3::exceptions::PyOverflowError::new_err(
                "cannot convert float infinity to integer",
            ));
        }
        raw.round_ties_even()
    } else {
        py.import("builtins")?
            .call_method1("round", (&doubled,))?
            .extract()?
    };
    if (raw - rounded).abs() > 1e-9 * raw.abs().max(rounded.abs()) {
        return Ok(false);
    }
    let second: f64 = operator.call_method1("mul", (2_i32, input))?.extract()?;
    Ok(second.round_ties_even() == 1.)
}

pub(super) fn is_object(source: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(source
        .getattr("dtype")?
        .getattr("kind")?
        .extract::<String>()?
        == "O")
}

pub(super) fn bound<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if value.hasattr("dtype")? {
        value.call_method0("item")
    } else {
        Ok(value.clone())
    }
}

pub(super) fn compare(
    source: &Bound<'_, PyAny>,
    value: &Bound<'_, PyAny>,
    lower: bool,
) -> PyResult<Vec<bool>> {
    let value = bound(value)?;
    source
        .getattr("flat")?
        .try_iter()?
        .map(|entry| {
            let entry = entry?;
            if lower {
                value.le(&entry)
            } else {
                entry.le(&value)
            }
        })
        .collect()
}

pub(super) fn absolute(source: &Bound<'_, PyAny>) -> PyResult<Vec<Py<PyAny>>> {
    let operator = source.py().import("operator")?;
    source
        .getattr("flat")?
        .try_iter()?
        .map(|entry| Ok(operator.call_method1("abs", (entry?,))?.unbind()))
        .collect()
}

pub(super) fn reduce<'py>(
    source: &Bound<'py, PyAny>,
    maximum: bool,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    reduce_values(source.getattr("flat")?.try_iter()?, maximum)
}

pub(super) fn reduce_values<'py>(
    values: impl IntoIterator<Item = PyResult<Bound<'py, PyAny>>>,
    maximum: bool,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let mut result: Option<Bound<'py, PyAny>> = None;
    for entry in values {
        let entry = entry?;
        result = Some(match result {
            None => entry,
            Some(previous) => {
                let retain = if maximum {
                    previous.ge(&entry)?
                } else {
                    previous.le(&entry)?
                };
                if retain { previous } else { entry }
            }
        });
    }
    Ok(result)
}
