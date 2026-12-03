//! Exact builtin scalar arithmetic for object-backed matrix elements.
use crate::protocol::value;
use matplotlib_gx_core::numeric::{
    complex::Value,
    integer,
    typed::{Operation, scalar},
};
use pyo3::{
    prelude::*,
    types::{PyBool, PyBytes, PyComplex, PyComplexMethods, PyDict, PyFloat, PyInt},
};

fn is_integer(v: &Bound<'_, PyAny>) -> bool {
    v.is_exact_instance_of::<PyInt>() || v.is_exact_instance_of::<PyBool>()
}
fn bytes(v: &Bound<'_, PyAny>) -> PyResult<Vec<u8>> {
    let count = v.call_method0("bit_length")?.extract::<usize>()? / 8 + 1;
    let options = PyDict::new(v.py());
    options.set_item("signed", true)?;
    v.call_method("to_bytes", (count, "little"), Some(&options))?
        .extract()
}
fn number(v: &Bound<'_, PyAny>) -> PyResult<Value> {
    if v.is_exact_instance_of::<PyComplex>() {
        let v = v.cast::<PyComplex>()?;
        Ok(Value {
            real: v.real(),
            imaginary: v.imag(),
        })
    } else {
        Ok(Value {
            real: v.extract()?,
            imaginary: 0.,
        })
    }
}

#[pyfunction]
pub(crate) fn numeric_builtin_binary<'py>(
    py: Python<'py>,
    left: &Bound<'py, PyAny>,
    right: &Bound<'py, PyAny>,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let operation = match name {
        "add" => Operation::Add,
        "multiply" => Operation::Multiply,
        _ => return Err(value("unsupported builtin scalar operation")),
    };
    let builtin = |v: &Bound<'_, PyAny>| {
        is_integer(v)
            || v.is_exact_instance_of::<PyFloat>()
            || v.is_exact_instance_of::<PyComplex>()
    };
    if !builtin(left) || !builtin(right) {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "exact builtin scalar operands required",
        ));
    }
    if is_integer(left) && is_integer(right) {
        let (a, b) = (bytes(left)?, bytes(right)?);
        let result = if operation == Operation::Add {
            integer::add_signed(&a, &b)
        } else {
            integer::multiply_signed(&a, &b)
        };
        let options = PyDict::new(py);
        options.set_item("signed", true)?;
        return py.get_type::<PyInt>().call_method(
            "from_bytes",
            (PyBytes::new(py, &result), "little"),
            Some(&options),
        );
    }
    let (a, b) = (number(left)?, number(right)?);
    if left.is_exact_instance_of::<PyComplex>() || right.is_exact_instance_of::<PyComplex>() {
        let result = scalar::python_complex(operation, a, b).map_err(value)?;
        Ok(PyComplex::from_doubles(py, result.real, result.imaginary).into_any())
    } else {
        let result = scalar::floating(
            matplotlib_gx_core::numeric::Precision::F64,
            operation,
            a.real,
            b.real,
        )
        .map_err(value)?;
        Ok(PyFloat::new(py, result.value).into_any())
    }
}
