//! Native orchestration of the explicit object-array arithmetic protocol.
use crate::protocol::{required, value};
use pyo3::{
    exceptions::{PyAttributeError, PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
    types::PyDict,
};

#[pyclass(frozen, module = "matplotlib_gx._native")]
struct ObjectFormatProduct {
    values: Vec<Py<PyAny>>,
    range: Option<Py<PyAny>>,
}

fn reduce<'py>(
    values: &[Py<PyAny>],
    py: Python<'py>,
    maximum: bool,
) -> PyResult<Bound<'py, PyAny>> {
    super::objects::reduce_values(values.iter().map(|x| Ok(x.bind(py).clone())), maximum)?
        .ok_or_else(|| {
            PyValueError::new_err(
                "zero-size array to reduction operation maximum which has no identity",
            )
        })
}

fn write(
    out: &Bound<'_, PyDict>,
    values: Vec<Py<PyAny>>,
    range: Option<Py<PyAny>>,
) -> PyResult<()> {
    out.set_item(
        "product",
        Py::new(out.py(), ObjectFormatProduct { values, range })?,
    )
}

pub(super) fn query<'py>(d: &Bound<'py, PyDict>, stage: &str) -> PyResult<Bound<'py, PyDict>> {
    let py = d.py();
    let out = PyDict::new(py);
    out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
    let operator = py.import("operator")?;
    if stage == "object_subtract" {
        let source = required(d, "locations")?;
        let offset = super::objects::bound(&required(d, "offset")?)?;
        let values = source
            .getattr("flat")?
            .try_iter()?
            .map(|v| Ok(operator.call_method1("sub", (v?, &offset))?.unbind()))
            .collect::<PyResult<Vec<_>>>()?;
        write(&out, values, None)?;
        return Ok(out);
    }
    let source = required(d, "product")?;
    let source: PyRef<'_, ObjectFormatProduct> = source.extract()?;
    match stage {
        "object_normalize" => {
            let order: f64 = required(d, "order")?.extract()?;
            let divisor = 10_f64.powf(order);
            if divisor.is_infinite() && order.is_finite() {
                return Err(PyOverflowError::new_err((34, "Result too large")));
            }
            let values = source
                .values
                .iter()
                .map(|v| {
                    Ok(operator
                        .call_method1("truediv", (v.bind(py), divisor))?
                        .unbind())
                })
                .collect::<PyResult<Vec<_>>>()?;
            let maximum = reduce(&values, py, true)?;
            let minimum = reduce(&values, py, false)?;
            let mut range = operator.call_method1("sub", (&maximum, &minimum))?;
            if range.eq(0)? {
                let absolute = values
                    .iter()
                    .map(|v| Ok(operator.call_method1("abs", (v.bind(py),))?.unbind()))
                    .collect::<PyResult<Vec<_>>>()?;
                range = reduce(&absolute, py, true)?;
            }
            if range.eq(0)? {
                range = 1_i32.into_pyobject(py)?.into_any();
            }
            write(&out, values, Some(range.unbind()))?;
        }
        "object_precision" => {
            let range = source
                .range
                .as_ref()
                .ok_or_else(|| value("expected normalized object product"))?
                .bind(py);
            let range: f64 = range.extract()?;
            if range.is_nan() {
                return Err(PyValueError::new_err("cannot convert float NaN to integer"));
            }
            if range.is_infinite() {
                return Err(PyOverflowError::new_err(
                    "cannot convert float infinity to integer",
                ));
            }
            if range <= 0. {
                return Err(PyValueError::new_err("math domain error"));
            }
            let order = range.log10().floor() as i32;
            let threshold = 1e-3 * 10_f64.powf(f64::from(order));
            let mut digits = (3 - order).max(0);
            let trim: bool = required(d, "trim")?.extract()?;
            let values = if trim {
                &source.values[..source.values.len().saturating_sub(2)]
            } else {
                &source.values
            };
            while digits >= 0 {
                let factor = 10_f64.powf(f64::from(digits));
                let scaled = if digits == 0 {
                    values.iter().map(|v| v.clone_ref(py)).collect()
                } else {
                    values
                        .iter()
                        .map(|v| Ok(operator.call_method1("mul", (v.bind(py), factor))?.unbind()))
                        .collect::<PyResult<Vec<_>>>()?
                };
                let mut rounded = Vec::with_capacity(scaled.len());
                for item in scaled {
                    let method = match item.bind(py).getattr("rint") {
                        Ok(method) => method,
                        Err(cause) if cause.is_instance_of::<PyAttributeError>(py) => {
                            let error = PyTypeError::new_err(format!(
                                "loop of ufunc does not support argument 0 of type {} which has no callable rint method",
                                item.bind(py).get_type().name()?
                            ));
                            error.set_cause(py, Some(cause));
                            return Err(error);
                        }
                        Err(error) => return Err(error),
                    };
                    rounded.push(method.call0()?.unbind());
                }
                if digits != 0 {
                    rounded = rounded
                        .iter()
                        .map(|v| {
                            Ok(operator
                                .call_method1("truediv", (v.bind(py), factor))?
                                .unbind())
                        })
                        .collect::<PyResult<Vec<_>>>()?;
                }
                let difference = values
                    .iter()
                    .zip(&rounded)
                    .map(|(a, b)| {
                        Ok(operator
                            .call_method1("sub", (a.bind(py), b.bind(py)))?
                            .unbind())
                    })
                    .collect::<PyResult<Vec<_>>>()?;
                let absolute = difference
                    .iter()
                    .map(|v| Ok(operator.call_method1("abs", (v.bind(py),))?.unbind()))
                    .collect::<PyResult<Vec<_>>>()?;
                if reduce(&absolute, py, true)?.lt(threshold)? {
                    digits -= 1;
                } else {
                    break;
                }
            }
            let digits = digits + 1;
            out.set_item("plain", format!("%1.{digits}f"))?;
            out.set_item("math", format!("$\\mathdefault{{%1.{digits}f}}$"))?;
        }
        _ => return Err(value("unknown object formatting stage")),
    }
    Ok(out)
}
