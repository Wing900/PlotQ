//! Storage-only transport for already promoted NumPy scalar operands.
use crate::{numeric_array, numeric_storage, protocol::value};
use matplotlib_gx_core::numeric::{
    Precision,
    complex::{self, Value},
    diagnostics::ErrorFlags,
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
#[pyo3(signature = (left, right, operation, *, integer_mode="absolute_guard", loop_mode="scalar", complex_mode="vector"))]
pub(crate) fn numeric_scalar_binary<'py>(
    py: Python<'py>,
    left: &Bound<'py, PyAny>,
    right: &Bound<'py, PyAny>,
    operation: &str,
    integer_mode: &str,
    loop_mode: &str,
    complex_mode: &str,
) -> PyResult<super::Query<'py>> {
    let fused = match complex_mode {
        "vector" => true,
        "baseline" => false,
        _ => return Err(value("unknown scalar complex ufunc source mode")),
    };
    if !matches!(loop_mode, "scalar" | "ufunc" | "python_complex") {
        return Err(value("unknown resolved scalar loop mode"));
    }
    let scalar_loop = loop_mode == "scalar";
    let integer_mode = match integer_mode {
        "absolute_guard" => scalar::IntegerMultiplyMode::AbsoluteGuard,
        "checked" => scalar::IntegerMultiplyMode::Checked,
        _ => return Err(value("unknown scalar integer multiplication source mode")),
    };
    let (operation, scalar_name, array_name) = match operation {
        "add" => (Operation::Add, "scalar add", "add"),
        "subtract" => (Operation::Subtract, "scalar subtract", "subtract"),
        "multiply" => (Operation::Multiply, "scalar multiply", "multiply"),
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
        let a = complex_value(left)?;
        let b = complex_value(right)?;
        let outcome = if loop_mode == "python_complex" {
            if precision != Precision::F64 {
                return Err(value("Python complex requires binary64 components"));
            }
            scalar::python_complex(operation, a, b).map(|value| complex::Outcome {
                value,
                flags: ErrorFlags::NONE,
            })
        } else if scalar_loop {
            scalar::complex(precision, operation, a, b)
        } else {
            scalar::complex_ufunc(
                precision,
                operation,
                a,
                b,
                dtype.getattr("char")?.extract::<char>()? == 'G',
                fused,
            )
        }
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
        if loop_mode == "python_complex" {
            return Err(value("Python complex requires complex storage"));
        }
        let a = numeric_storage::read_preserving_nan(left)?;
        let b = numeric_storage::read_preserving_nan(right)?;
        let mut outcome =
            scalar::real(a.storage, operation, a.values[0], b.values[0], integer_mode)
                .map_err(value)?;
        if !scalar_loop {
            if let matplotlib_gx_core::numeric::typed::Scalar::Float(number) = outcome.value {
                let operands = if operation == Operation::Subtract {
                    [a.values[0].float(), b.values[0].float()]
                } else {
                    [b.values[0].float(), a.values[0].float()]
                };
                outcome.value = matplotlib_gx_core::numeric::typed::Scalar::Float(
                    float_storage::propagate_nan(number, &operands),
                );
            } else {
                // Integer ufunc loops wrap without scalar overflow diagnostics.
                outcome.flags = ErrorFlags::NONE;
            }
        }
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
        (
            if scalar_loop { scalar_name } else { array_name },
            flags.bits(),
            0,
        ),
    ))
}
