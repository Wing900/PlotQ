//! Pure numeric array query stages; Python publishes each returned source event.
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
type Query<'py> = (Bound<'py, PyAny>, Event);
fn error(value: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(value.to_string())
}

/// Evaluate one verified unary ndarray operation from exact source storage.
#[pyfunction]
pub(crate) fn numeric_unary<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    operation: &str,
) -> PyResult<Query<'py>> {
    let operation = match operation {
        "exp2" => Operation::Exp2,
        "sinh" => Operation::Sinh,
        "arcsinh" => Operation::Asinh,
        _ => return Err(error("unverified native unary operation")),
    };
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
