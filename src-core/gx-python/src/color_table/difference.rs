//! Scalar subtraction declarations preserve Python integer and NumPy source modes.
use super::numeric;
use matplotlib_gx_core::{
    color::{
        affine,
        typed::{Buffer, Operation, Scalar, Storage},
    },
    numeric::{
        diagnostics::{BinaryOperation, ErrorFlags},
        integer,
    },
};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyBytes, PyDict, PyFloat, PyInt},
};

type ResultValue<'py> = (Bound<'py, PyAny>, (&'static str, u8, u8));
fn integer_bytes(value: &Bound<'_, PyAny>) -> PyResult<Vec<u8>> {
    let bits = value.call_method0("bit_length")?.extract::<usize>()?;
    let kwargs = PyDict::new(value.py());
    kwargs.set_item("signed", true)?;
    value
        .call_method("to_bytes", (bits / 8 + 1, "little"), Some(&kwargs))?
        .extract()
}
fn typed(value: &Bound<'_, PyAny>) -> PyResult<Buffer> {
    let data = numeric::read(&numeric::array(value.py(), value)?)?;
    if data.values.len() != 1 {
        return Err(PyValueError::new_err("normalization bound must be scalar"));
    }
    Ok(data)
}
fn weak(value: &Bound<'_, PyAny>, other: Storage) -> PyResult<Buffer> {
    let storage = if value.is_instance_of::<PyFloat>() && !matches!(other, Storage::Float(_)) {
        Storage::Float(matplotlib_gx_core::numeric::Precision::F64)
    } else {
        other
    };
    let entry = if matches!(storage, Storage::Float(_)) {
        storage.cast(Scalar::Float(value.extract::<f64>()?))
    } else {
        let wide = matches!(storage, Storage::Signed(64) | Storage::Unsigned(64));
        let overflow = if wide {
            "int too big to convert"
        } else {
            "Python int too large to convert to C long"
        };
        let integer = value
            .extract::<i128>()
            .map_err(|_| pyo3::exceptions::PyOverflowError::new_err(overflow))?;
        let (minimum, maximum) = match storage {
            Storage::Signed(64) => (i128::from(i64::MIN), i128::from(i64::MAX)),
            Storage::Unsigned(64) => (i128::from(i64::MIN), i128::from(u64::MAX)),
            Storage::Unsigned(32) => (
                std::ffi::c_long::MIN as i128,
                std::ffi::c_ulong::MAX as i128,
            ),
            _ => (std::ffi::c_long::MIN as i128, std::ffi::c_long::MAX as i128),
        };
        if integer < minimum || integer > maximum {
            return Err(pyo3::exceptions::PyOverflowError::new_err(overflow));
        }
        let converted = storage.cast(Scalar::Integer(integer));
        if converted.integer() != integer {
            return Err(pyo3::exceptions::PyOverflowError::new_err(format!(
                "Python integer {integer} out of bounds for {}",
                storage.name()
            )));
        }
        converted
    };
    Ok(Buffer {
        storage,
        shape: vec![],
        values: vec![entry],
    })
}
pub(super) fn subtract<'py>(
    py: Python<'py>,
    high: &Bound<'py, PyAny>,
    low: &Bound<'py, PyAny>,
    scalar: bool,
) -> PyResult<ResultValue<'py>> {
    let python_high =
        high.get_type().is(py.get_type::<PyInt>()) || high.get_type().is(py.get_type::<PyFloat>());
    let python_low =
        low.get_type().is(py.get_type::<PyInt>()) || low.get_type().is(py.get_type::<PyFloat>());
    if high.get_type().is(py.get_type::<PyInt>()) && low.get_type().is(py.get_type::<PyInt>()) {
        let bytes = integer::subtract_signed(&integer_bytes(high)?, &integer_bytes(low)?);
        let kwargs = PyDict::new(py);
        kwargs.set_item("signed", true)?;
        let result = py.get_type::<PyInt>().call_method(
            "from_bytes",
            (PyBytes::new(py, &bytes), "little"),
            Some(&kwargs),
        )?;
        return Ok((result, ("scalar subtract", 0, 0)));
    }
    if python_high && python_low {
        let result = high.extract::<f64>()? - low.extract::<f64>()?;
        return Ok((
            PyFloat::new(py, result).into_any(),
            ("scalar subtract", 0, 0),
        ));
    }
    let (high, low) = if python_high {
        let low = typed(low)?;
        (weak(high, low.storage)?, low)
    } else if python_low {
        let high = typed(high)?;
        let low = weak(low, high.storage)?;
        (high, low)
    } else {
        (typed(high)?, typed(low)?)
    };
    let storage = high.storage.promoted(low.storage);
    let (value, flags) = if let Storage::Float(p) = storage {
        let outcome = affine::assignment(
            BinaryOperation::Subtract,
            p,
            p,
            high.values[0].float(),
            low.values[0].float(),
        );
        (Scalar::Float(outcome.value), outcome.flags)
    } else {
        let outcome = storage
            .inplace_outcome(high.values[0], low.values[0], storage, Operation::Subtract)
            .map_err(|e| numeric::error(py, e))?;
        let exact = high.values[0].integer() - low.values[0].integer();
        let flags = if scalar && outcome.value.integer() != exact {
            ErrorFlags::OVERFLOW
        } else {
            ErrorFlags::NONE
        };
        (outcome.value, flags)
    };
    let buffer = Buffer {
        storage,
        shape: vec![],
        values: vec![value],
    };
    Ok((
        numeric::query(py, &buffer)?,
        (
            if scalar {
                "scalar subtract"
            } else {
                "subtract"
            },
            flags.bits(),
            0,
        ),
    ))
}
