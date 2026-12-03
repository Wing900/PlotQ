//! Ordered matrix writes preserve ndarray storage and user-defined callbacks.
use crate::protocol::value;
use matplotlib_gx_core::geometry::affine::rotation::{self, Scalar};
use pyo3::{
    prelude::*,
    types::{PyBool, PyComplex, PyComplexMethods, PyFloat, PyInt},
};

fn scalar(input: &Bound<'_, PyAny>) -> PyResult<Option<Scalar>> {
    if input.is_exact_instance_of::<PyFloat>()
        || input.is_exact_instance_of::<PyInt>()
        || input.is_exact_instance_of::<PyBool>()
    {
        Ok(Some(Scalar::Real(input.extract()?)))
    } else if input.is_exact_instance_of::<PyComplex>() {
        let value = input.cast::<PyComplex>()?;
        Ok(Some(Scalar::Complex([value.real(), value.imag()])))
    } else {
        Ok(None)
    }
}

fn object(py: Python<'_>, result: Scalar) -> Bound<'_, PyAny> {
    match result {
        Scalar::Real(value) => PyFloat::new(py, value).into_any(),
        Scalar::Complex([real, imag]) => PyComplex::from_doubles(py, real, imag).into_any(),
    }
}

fn product<'py>(factor: f64, input: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    match scalar(input)? {
        Some(input_value) => Ok(object(
            input.py(),
            rotation::product(factor, input_value).map_err(value)?,
        )),
        // Explicit foreign scalar protocol: builtin real/complex arithmetic
        // above never delegates to Python operators.
        None => PyFloat::new(input.py(), factor).mul(input),
    }
}

fn combine<'py>(
    left: Bound<'py, PyAny>,
    right: Bound<'py, PyAny>,
    subtract: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let builtin = |v: &Bound<'_, PyAny>| {
        v.is_exact_instance_of::<PyFloat>() || v.is_exact_instance_of::<PyComplex>()
    };
    if builtin(&left)
        && builtin(&right)
        && let (Some(a), Some(b)) = (scalar(&left)?, scalar(&right)?)
    {
        return Ok(object(
            left.py(),
            rotation::combine(a, b, subtract).map_err(value)?,
        ));
    }
    // Foreign multiplication may return arbitrary integers or another object.
    // Preserve that explicit operator protocol without coercing its result.
    if subtract {
        left.sub(right)
    } else {
        left.add(right)
    }
}

#[pyfunction]
pub(crate) fn affine_rotation_coefficient(theta: &Bound<'_, PyAny>, cosine: bool) -> PyResult<f64> {
    let theta: f64 = theta.extract()?;
    if theta.is_infinite() {
        return Err(value("math domain error"));
    }
    rotation::coefficient(theta, cosine).map_err(value)
}

#[pyfunction]
pub(crate) fn affine_rotate_matrix(
    matrix: &Bound<'_, PyAny>,
    a: f64,
    b: f64,
    x: [Bound<'_, PyAny>; 3],
    y: [Bound<'_, PyAny>; 3],
) -> PyResult<()> {
    // Only exact binary64 ndarray writes have no overload or narrowing-warning
    // callbacks. Other stores must compute each expression after the preceding
    // write, including any user changes to the floating environment.
    if matrix.is_exact_instance_of::<numpy::PyUntypedArray>()
        && matrix.cast::<numpy::PyArrayDyn<f64>>().is_ok()
        && x.iter()
            .chain(y.iter())
            .all(|v| v.is_exact_instance_of::<PyFloat>())
    {
        let input = [
            [x[0].extract()?, x[1].extract()?, x[2].extract()?],
            [y[0].extract()?, y[1].extract()?, y[2].extract()?],
        ];
        let output = rotation::rows(a, b, input).map_err(value)?;
        for (row, values) in output.into_iter().enumerate() {
            for (column, value) in values.into_iter().enumerate() {
                matrix.set_item((row, column), value)?;
            }
        }
    } else {
        for row in 0..2 {
            for column in 0..3 {
                let (left, right) = if row == 0 {
                    (product(a, &x[column])?, product(b, &y[column])?)
                } else {
                    (product(b, &x[column])?, product(a, &y[column])?)
                };
                matrix.set_item((row, column), combine(left, right, row == 0)?)?;
            }
        }
    }
    Ok(())
}
