//! Object-array spacing and comparison callbacks; reuse the native index sorter.
use matplotlib_gx_core::solve::axis::logit_selection;
use pyo3::{
    exceptions::{PyAttributeError, PyTypeError},
    prelude::*,
};
use std::cell::RefCell;

pub(super) struct Key {
    minimum: Py<PyAny>,
    total: Py<PyAny>,
}

pub(super) fn spacing(source: &Bound<'_, PyAny>) -> PyResult<Vec<Key>> {
    let py = source.py();
    let operator = py.import("operator")?;
    let mut values = source
        .getattr("flat")?
        .try_iter()?
        .map(|v| Ok(operator.call_method1("truediv", (1_i32, v?))?.unbind()))
        .collect::<PyResult<Vec<_>>>()?;
    values = values
        .iter()
        .map(|v| Ok(operator.call_method1("sub", (v.bind(py), 1_i32))?.unbind()))
        .collect::<PyResult<Vec<_>>>()?;
    let mut logarithms = Vec::with_capacity(values.len());
    for item in values {
        let method = match item.bind(py).getattr("log") {
            Ok(method) => method,
            Err(cause) if cause.is_instance_of::<PyAttributeError>(py) => {
                let error = PyTypeError::new_err(format!(
                    "loop of ufunc does not support argument 0 of type {} which has no callable log method",
                    item.bind(py).get_type().name()?
                ));
                error.set_cause(py, Some(cause));
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        logarithms.push(method.call0()?.unbind());
    }
    let values = logarithms
        .iter()
        .map(|v| Ok(operator.call_method1("neg", (v.bind(py),))?.unbind()))
        .collect::<PyResult<Vec<_>>>()?;
    let differences = values
        .windows(2)
        .map(|pair| {
            Ok(operator
                .call_method1("sub", (pair[1].bind(py), pair[0].bind(py)))?
                .unbind())
        })
        .collect::<PyResult<Vec<_>>>()?;
    let infinity = f64::INFINITY.into_pyobject(py)?.into_any();
    let zero = 0_f64.into_pyobject(py)?.into_any();
    let mut minima = Vec::with_capacity(differences.len() + 1);
    for index in 0..=differences.len() {
        let left = index
            .checked_sub(1)
            .map(|i| differences[i].bind(py))
            .unwrap_or(&infinity);
        let right = differences
            .get(index)
            .map(|v| v.bind(py))
            .unwrap_or(&infinity);
        minima.push(if left.le(right)? {
            left.clone().unbind()
        } else {
            right.clone().unbind()
        });
    }
    let mut keys = Vec::with_capacity(minima.len());
    for (index, minimum) in minima.into_iter().enumerate() {
        let left = index
            .checked_sub(1)
            .map(|i| differences[i].bind(py))
            .unwrap_or(&zero);
        let right = differences.get(index).map(|v| v.bind(py)).unwrap_or(&zero);
        keys.push(Key {
            minimum,
            total: operator.call_method1("add", (left, right))?.unbind(),
        });
    }
    Ok(keys)
}

pub(super) fn sort(keys: &[Key], count: usize, py: Python<'_>) -> PyResult<Vec<usize>> {
    if count > keys.len() {
        return Err(pyo3::exceptions::PyIndexError::new_err(format!(
            "index {} is out of bounds for axis 0 with size {}",
            keys.len(),
            keys.len()
        )));
    }
    let failure = RefCell::new(None);
    let indices = logit_selection::sort_by(count, |a, b| {
        if failure.borrow().is_some() {
            return false;
        }
        let compare = || -> PyResult<bool> {
            for (left, right) in [
                (&keys[a].minimum, &keys[b].minimum),
                (&keys[a].total, &keys[b].total),
            ] {
                let (left, right) = (left.bind(py), right.bind(py));
                if !left.is(right) && !left.eq(right)? {
                    return left.lt(right);
                }
            }
            Ok(false)
        };
        match compare() {
            Ok(result) => result,
            Err(error) => {
                *failure.borrow_mut() = Some(error);
                false
            }
        }
    });
    if let Some(error) = failure.into_inner() {
        Err(error)
    } else {
        Ok(indices)
    }
}
