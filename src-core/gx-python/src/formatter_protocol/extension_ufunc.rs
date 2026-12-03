//! Explicit user ufunc dispatch with native plain-real array leaves.
use crate::numeric_storage;
use matplotlib_gx_core::numeric::{
    extension_ops::{self as core, Operation},
    typed::Storage,
};
use pyo3::{
    exceptions::{PyMemoryError, PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::PyTuple,
};

pub(in crate::formatter_protocol) fn overridden(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    let Ok(method) = value.get_type().getattr("__array_ufunc__") else {
        return Ok(false);
    };
    let base = value
        .py()
        .import("numpy")?
        .getattr("ndarray")?
        .getattr("__array_ufunc__")?;
    Ok(!method.is(&base))
}

fn error(error: core::Error) -> PyErr {
    match error {
        core::Error::Allocation => PyMemoryError::new_err("native ufunc allocation failed"),
        core::Error::Runtime(error) => PyRuntimeError::new_err(error.to_string()),
        core::Error::Shape => PyValueError::new_err("operands could not be broadcast together"),
        core::Error::Declaration => PyTypeError::new_err("invalid native real ufunc declaration"),
    }
}
fn product<'py>(
    py: Python<'py>,
    outcome: core::Outcome,
    name: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let array = numeric_storage::query_preserving_nan(py, &outcome.output)?;
    if outcome.flags.bits() != 0 {
        py.import("matplotlib_gx.frontend.numeric_diagnostics")?
            .call_method1("publish", (vec![(name, outcome.flags.bits(), 0_u8)],))?;
    }
    if outcome.output.shape.is_empty() {
        array.get_item(PyTuple::empty(py))
    } else {
        Ok(array)
    }
}

pub(super) fn unary<'py>(name: &str, value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = value.py();
    let np = py.import("numpy")?;
    if overridden(value)? {
        return np.getattr(name)?.call1((value,));
    }
    let operation = match name {
        "isfinite" => Operation::Finite,
        "absolute" => Operation::Absolute,
        "rint" => Operation::Round,
        "log" => Operation::Log,
        _ => return Err(PyTypeError::new_err("unknown native unary expression")),
    };
    let array = np.call_method1("asarray", (value,))?;
    let input = numeric_storage::read_preserving_nan(&array)?;
    let mode = if name == "log" {
        let dtype = np.call_method1(
            "dtype",
            (core::floating_storage(input.storage).map_err(error)?.name(),),
        )?;
        py.import("matplotlib_gx.frontend.numeric_source_modes")?
            .call_method1("unary_source_mode", ("log", dtype))?
            .extract::<String>()?
            == "numpy_fma32"
    } else {
        false
    };
    product(
        py,
        core::unary(operation, &input, mode).map_err(error)?,
        name,
    )
}

pub(super) fn binary<'py>(
    name: &str,
    left: &Bound<'py, PyAny>,
    right: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = left.py();
    let np = py.import("numpy")?;
    if overridden(left)? || overridden(right)? {
        return np.getattr(name)?.call1((left, right));
    }
    let operation = match name {
        "add" => Operation::Add,
        "subtract" => Operation::Subtract,
        "multiply" => Operation::Multiply,
        "divide" => Operation::Divide,
        "equal" => Operation::Equal,
        "less_equal" => Operation::LessEqual,
        "bitwise_and" => Operation::And,
        "bitwise_or" => Operation::Or,
        _ => return Err(PyTypeError::new_err("unknown native binary expression")),
    };
    let dtype = np.call_method1("result_type", (left, right))?;
    let mut storage = numeric_storage::dtype_storage(&dtype)?;
    if name == "divide" && !matches!(storage, Storage::Float(_)) {
        storage = Storage::Float(matplotlib_gx_core::numeric::Precision::F64);
    }
    let left = numeric_storage::read_preserving_nan(&np.call_method1("asarray", (left,))?)?;
    let right = numeric_storage::read_preserving_nan(&np.call_method1("asarray", (right,))?)?;
    product(
        py,
        core::binary(operation, &left, &right, storage).map_err(error)?,
        name,
    )
}

/// Native expression order inside source isclose's invalid-only policy context.
pub(super) fn close<'py>(left: &Bound<'py, PyAny>, right: &Bound<'py, PyAny>) -> PyResult<bool> {
    let py = left.py();
    let np = py.import("numpy")?;
    let left = np.call_method1("asanyarray", (left,))?;
    let right = np.call_method1("asanyarray", (right,))?;
    let kwargs = pyo3::types::PyDict::new(py);
    kwargs.set_item("invalid", "ignore")?;
    let context = np.getattr("errstate")?.call((), Some(&kwargs))?;
    context.call_method0("__enter__")?;
    let result = (|| {
        let difference = binary("subtract", &left, &right)?;
        let difference = unary("absolute", &difference)?;
        let absolute = unary("absolute", &right)?;
        let relative = binary(
            "multiply",
            &1e-7_f64.into_pyobject(py)?.into_any(),
            &absolute,
        )?;
        let tolerance = binary("add", &1e-8_f64.into_pyobject(py)?.into_any(), &relative)?;
        let close = binary("less_equal", &difference, &tolerance)?;
        let finite = unary("isfinite", &right)?;
        let close = binary("bitwise_and", &close, &finite)?;
        let equal = binary("equal", &left, &right)?;
        binary("bitwise_or", &close, &equal)
    })();
    // NumPy's errstate context restores its complete context token, including
    // error callbacks changed by an explicit user hook inside the expression.
    context.call_method1("__exit__", (py.None(), py.None(), py.None()))?;
    result?.is_truthy()
}
