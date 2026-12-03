//! Pure numeric array query stages; Python publishes each returned source event.
pub(crate) mod scalar;
pub(crate) mod builtin;
use crate::numeric_array::{self, Scalar};
use matplotlib_gx_core::numeric::{
    Float16, Precision,
    transcendental::{self, Operation},
};
use numpy::{
    IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{exceptions::PyValueError, prelude::*};

type Event = (&'static str, u8, u8);
pub(crate) type Query<'py> = (Bound<'py, PyAny>, Event);
fn error(value: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(value.to_string())
}

/// Evaluate one verified unary ndarray operation from exact source storage.
#[pyfunction]
#[pyo3(signature = (data, operation, *, source_mode="system"))]
pub(crate) fn numeric_unary<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    operation: &str,
    source_mode: &str,
) -> PyResult<Query<'py>> {
    if source_mode != "system" && !(source_mode == "numpy_fma32" && operation == "log") {
        return Err(error("invalid numeric unary source mode"));
    }
    let operation = match operation {
        "log" if source_mode == "numpy_fma32" => Operation::LnFma32,
        "log" => Operation::Ln,
        "log2" => Operation::Log2,
        "log10" => Operation::Log10,
        "exp2" => Operation::Exp2,
        "sinh" => Operation::Sinh,
        "arcsinh" => Operation::Asinh,
        _ => return Err(error("unverified native unary operation")),
    };
    crate::numeric_object::scalar_method_failure(py, data, operation.name())?;
    let mut half = Vec::new();
    let mut single = Vec::new();
    let mut double = Vec::new();
    let declaration = numeric_array::visit(data, |value| {
        match value {
            Scalar::Half(value) => half.push(value),
            Scalar::Single(value) => single.push(value),
            Scalar::Double(value) => double.push(value),
            Scalar::Integer(_) => {
                return Err(error("unary stage requires floating ndarray storage"));
            }
        }
        Ok(())
    })?;
    macro_rules! evaluate {
        ($input:expr,$zero:expr,$evaluate:path) => {{
            let input = $input;
            let mut output = vec![$zero; input.len()];
            let flags = $evaluate(operation, &input, &mut output).map_err(error)?;
            let array = ArrayD::from_shape_vec(IxDyn(&declaration.shape), output).map_err(error)?;
            Ok((
                array.into_pyarray(py).into_any(),
                (operation.name(), flags.bits(), 0),
            ))
        }};
    }
    match declaration.precision() {
        Some(Precision::F16) => evaluate!(half, Float16::ZERO, transcendental::evaluate_f16),
        Some(Precision::F32) => evaluate!(single, 0_f32, transcendental::evaluate_f32),
        Some(Precision::F64) => evaluate!(double, 0_f64, transcendental::evaluate_f64),
        None => Err(error("unary stage requires floating ndarray storage")),
    }
}

fn precision(value: &str) -> PyResult<Precision> {
    match value {
        "float16" => Ok(Precision::F16),
        "float32" => Ok(Precision::F32),
        "float64" => Ok(Precision::F64),
        _ => Err(error("numeric stage requires floating result dtype")),
    }
}

/// Publish weak-scalar overflow before the array operation starts.
#[pyfunction]
pub(crate) fn numeric_weak_operand(value: f64, dtype: &str) -> PyResult<(f64, Event)> {
    let result = matplotlib_gx_core::numeric::diagnostics::weak_operand(value, precision(dtype)?);
    Ok((result.value, ("cast", result.flags.bits(), 0)))
}

/// Evaluate one broadcast array operation with shared native IEEE diagnostics.
#[pyfunction]
pub(crate) fn numeric_binary<'py>(
    py: Python<'py>,
    left: &Bound<'py, PyAny>,
    right: &Bound<'py, PyAny>,
    dtype: &str,
    operation: &str,
) -> PyResult<Query<'py>> {
    use matplotlib_gx_core::numeric::diagnostics::{self, BinaryOperation, ErrorFlags};
    let p = precision(dtype)?;
    let (operation, name) = match operation {
        "divide" => (BinaryOperation::Divide, "divide"),
        "add" => (BinaryOperation::Add, "add"),
        "multiply" => (BinaryOperation::Multiply, "multiply"),
        _ => return Err(error("unsupported numeric array operation")),
    };
    let mut lhs = Vec::new();
    let left = numeric_array::visit(left, |v| {
        lhs.push(v.arithmetic_float());
        Ok(())
    })?;
    let mut rhs = Vec::new();
    let right = numeric_array::visit(right, |v| {
        rhs.push(v.arithmetic_float());
        Ok(())
    })?;
    if left.shape != right.shape {
        return Err(error("numeric operands must have declared broadcast shape"));
    }
    let mut flags = ErrorFlags::NONE;
    for (value, operand) in lhs.iter_mut().zip(rhs) {
        let result = diagnostics::binary(operation, p, *value, operand);
        *value = result.value;
        flags = flags.union(result.flags);
    }
    macro_rules! output {
        ($values:expr) => {{
            let result = ArrayD::from_shape_vec(IxDyn(&left.shape), $values).map_err(error)?;
            Ok((result.into_pyarray(py).into_any(), (name, flags.bits(), 0)))
        }};
    }
    match p {
        Precision::F16 => output!(lhs.into_iter().map(Float16::from_f64).collect()),
        Precision::F32 => output!(lhs.into_iter().map(|v| v as f32).collect()),
        Precision::F64 => output!(lhs),
    }
}

/// Cast one ufunc preparation operand, retaining copied-buffer callback semantics.
/// This entry handles widening/same-type arithmetic promotion; no fallback cast.
#[pyfunction]
#[pyo3(signature = (data, dtype, scalar=false))]
pub(crate) fn numeric_cast<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    dtype: &str,
    scalar: bool,
) -> PyResult<Query<'py>> {
    use matplotlib_gx_core::numeric::{
        diagnostics::{self, ErrorFlags},
        float_storage, half_storage,
    };
    let p = precision(dtype)?;
    let mut half = Vec::new();
    let mut single = Vec::new();
    let mut double = Vec::new();
    let mut flags = ErrorFlags::NONE;
    let declaration = numeric_array::visit(data, |value| {
        match p {
            Precision::F64 => double.push(match value {
                Scalar::Single(value) => {
                    let result = float_storage::cast_single(value);
                    if !scalar {
                        flags = flags.union(result.flags);
                    }
                    result.value
                }
                Scalar::Half(value) if scalar => {
                    float_storage::cast_single(f32::from_bits(half_storage::expand(
                        value.to_bits(),
                    )))
                    .value
                }
                _ => value.arithmetic_float(),
            }),
            Precision::F32 => single.push(match value {
                Scalar::Half(value) => f32::from_bits(half_storage::expand(value.to_bits())),
                Scalar::Single(value) => value,
                Scalar::Integer(value) => value as f32,
                Scalar::Double(_) => return Err(error("numeric cast requires widening promotion")),
            }),
            Precision::F16 => half.push(match value {
                Scalar::Half(value) => value,
                Scalar::Integer(value) => {
                    let cast = diagnostics::cast_float(value as f64, p);
                    flags = flags.union(cast.flags);
                    Float16::from_f64(cast.value)
                }
                _ => return Err(error("numeric cast requires widening promotion")),
            }),
        }
        Ok(())
    })?;
    macro_rules! output {
        ($values:expr) => {{
            let result =
                ArrayD::from_shape_vec(IxDyn(&declaration.shape), $values).map_err(error)?;
            Ok((
                result.into_pyarray(py).into_any(),
                ("cast", flags.bits(), 0),
            ))
        }};
    }
    match p {
        Precision::F16 => output!(half),
        Precision::F32 => output!(single),
        Precision::F64 => output!(double),
    }
}
