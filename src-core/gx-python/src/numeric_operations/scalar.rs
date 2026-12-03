//! Storage-only transport for already promoted NumPy scalar operands.
use crate::{numeric_array, numeric_storage, protocol::value};
use matplotlib_gx_core::numeric::{
    Precision,
    complex::Value,
    float_storage,
    typed::{Buffer, Operation, scalar},
};
use numpy::{
    Complex32, Complex64, IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{prelude::*, types::PyTuple};

fn shape(input: &Bound<'_, PyAny>) -> PyResult<()> {
    if input.getattr("shape")?.extract::<Vec<usize>>()?.is_empty() {
        Ok(())
    } else {
        Err(value("scalar operation requires zero-dimensional storage"))
    }
}

fn complex_value(input: &Bound<'_, PyAny>) -> PyResult<Value> {
    let mut result = None;
    numeric_array::visit_complex(input, |entry| {
        result = Some(Value {
            real: entry.real.arithmetic_float(),
            imaginary: entry.imaginary.arithmetic_float(),
        });
        Ok(())
    })?;
    result.ok_or_else(|| value("empty complex scalar storage"))
}

/// Operand coercion and notification belong to the caller, in source order.
#[pyfunction]
#[pyo3(signature = (left, right, operation, *, integer_mode="absolute_guard"))]
pub(crate) fn numeric_scalar_binary<'py>(
    py: Python<'py>,
    left: &Bound<'py, PyAny>,
    right: &Bound<'py, PyAny>,
    operation: &str,
    integer_mode: &str,
) -> PyResult<super::Query<'py>> {
    let integer_mode = match integer_mode {
        "absolute_guard" => scalar::IntegerMultiplyMode::AbsoluteGuard,
        "checked" => scalar::IntegerMultiplyMode::Checked,
        _ => return Err(value("unknown scalar integer multiplication source mode")),
    };
    let (operation, name) = match operation {
        "add" => (Operation::Add, "scalar add"),
        "subtract" => (Operation::Subtract, "scalar subtract"),
        "multiply" => (Operation::Multiply, "scalar multiply"),
        _ => return Err(value("unsupported numeric scalar operation")),
    };
    shape(left)?;
    shape(right)?;
    let dtype = left.getattr("dtype")?;
    if !dtype.eq(right.getattr("dtype")?)? {
        return Err(value("scalar operands require identical promoted dtype"));
    }
    let kind: char = dtype.getattr("kind")?.extract()?;
    let (output, flags) = if kind == 'c' {
        let precision = match dtype.getattr("itemsize")?.extract::<usize>()? {
            8 => Precision::F32,
            16 => Precision::F64,
            _ => return Err(value("unsupported complex scalar precision")),
        };
        let outcome = scalar::complex(
            precision,
            operation,
            complex_value(left)?,
            complex_value(right)?,
        )
        .map_err(value)?;
        let Value { real, imaginary } = outcome.value;
        let output = if precision == Precision::F32 {
            ArrayD::from_elem(
                IxDyn(&[]),
                Complex32::new(
                    float_storage::narrow_single_storage(real),
                    float_storage::narrow_single_storage(imaginary),
                ),
            )
            .into_pyarray(py)
            .into_any()
        } else {
            ArrayD::from_elem(IxDyn(&[]), Complex64::new(real, imaginary))
                .into_pyarray(py)
                .into_any()
        };
        (output, outcome.flags)
    } else {
        let a = numeric_storage::read_preserving_nan(left)?;
        let b = numeric_storage::read_preserving_nan(right)?;
        let outcome = scalar::real(a.storage, operation, a.values[0], b.values[0], integer_mode)
            .map_err(value)?;
        let output = numeric_storage::query_preserving_nan(
            py,
            &Buffer {
                storage: a.storage,
                shape: vec![],
                values: vec![outcome.value],
            },
        )?;
        (output, outcome.flags)
    };
    Ok((
        output.get_item(PyTuple::empty(py))?,
        (name, flags.bits(), 0),
    ))
}
