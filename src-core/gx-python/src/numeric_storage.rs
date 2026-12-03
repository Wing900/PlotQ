//! Typed real ndarray declarations and explicit query/writeback boundaries.
use matplotlib_gx_core::numeric::{
    Float16, Precision,
    typed::{Buffer, Operation, Scalar, Storage, TypedError},
};
use numpy::{
    IntoPyArray, PyReadwriteArrayDyn,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{
    exceptions::{PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
    types::PyFloat,
};

pub(crate) fn error(py: Python<'_>, error: TypedError) -> PyErr {
    match error {
        TypedError::Casting {
            operation,
            result,
            target,
        } => {
            let exception = (|| -> PyResult<PyErr> {
                let np = py.import("numpy")?;
                let function = np.getattr(match operation {
                    Operation::Add => "add",
                    Operation::Subtract => "subtract",
                    Operation::Multiply => "multiply",
                })?;
                let from = np.getattr("dtype")?.call1((result.name(),))?;
                let to = np.getattr("dtype")?.call1((target.name(),))?;
                let class = np
                    .getattr("_core")?
                    .getattr("_exceptions")?
                    .getattr("_UFuncOutputCastingError")?;
                Ok(PyErr::from_value(class.call1((
                    function,
                    "same_kind",
                    from,
                    to,
                    2,
                ))?))
            })();
            exception.unwrap_or_else(|error| error)
        }
        TypedError::Overflow => {
            PyOverflowError::new_err("Python integer is out of bounds for the color dtype")
        }
        TypedError::ClipBytes => PyValueError::new_err(
            "clip cannot be false while bytes is true as uint8 does not support values below 0 or above 255.",
        ),
        other => PyValueError::new_err(format!("typed color operation: {other:?}")),
    }
}

pub(crate) fn array<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    py.import("numpy")?.getattr("asarray")?.call1((value,))
}

pub(crate) fn read(value: &Bound<'_, PyAny>) -> PyResult<Buffer> {
    read_with_nan_mode(value, false)
}
pub(crate) fn read_preserving_nan(value: &Bound<'_, PyAny>) -> PyResult<Buffer> {
    read_with_nan_mode(value, true)
}
/// Resolve real storage metadata without reading or promoting array elements.
pub(crate) fn storage(value: &Bound<'_, PyAny>) -> PyResult<Storage> {
    let dtype = value.getattr("dtype")?;
    dtype_storage(&dtype)
}

pub(crate) fn dtype_storage(dtype: &Bound<'_, PyAny>) -> PyResult<Storage> {
    let kind = dtype.getattr("kind")?.extract::<char>()?;
    let width = dtype.getattr("itemsize")?.extract::<u8>()?;
    let storage = match (kind, width) {
        ('b', 1) => Storage::Bool,
        ('i', 1 | 2 | 4 | 8) => Storage::Signed(width * 8),
        ('u', 1 | 2 | 4 | 8) => Storage::Unsigned(width * 8),
        ('f', 2) => Storage::Float(Precision::F16),
        ('f', 4) => Storage::Float(Precision::F32),
        ('f', 8) => Storage::Float(Precision::F64),
        _ => {
            return Err(PyTypeError::new_err(
                "color declaration requires a real numeric ndarray",
            ));
        }
    };
    Ok(storage)
}
fn read_with_nan_mode(value: &Bound<'_, PyAny>, preserve: bool) -> PyResult<Buffer> {
    let storage = storage(value)?;
    let mut values = Vec::new();
    let declaration = crate::numeric_array::visit(value, |value| {
        values.push(match value {
            crate::numeric_array::Scalar::Integer(integer) => Scalar::Integer(integer),
            value => Scalar::Float(if preserve {
                value.float_preserving_nan()
            } else {
                value.float()
            }),
        });
        Ok(())
    })?;
    Ok(Buffer {
        storage,
        shape: declaration.shape,
        values,
    })
}

pub(crate) fn query<'py>(py: Python<'py>, buffer: &Buffer) -> PyResult<Bound<'py, PyAny>> {
    query_mode(py, buffer, false)
}
pub(crate) fn query_preserving_nan<'py>(
    py: Python<'py>,
    buffer: &Buffer,
) -> PyResult<Bound<'py, PyAny>> {
    query_mode(py, buffer, true)
}
fn query_mode<'py>(
    py: Python<'py>,
    buffer: &Buffer,
    preserve: bool,
) -> PyResult<Bound<'py, PyAny>> {
    macro_rules! query {
        ($convert:expr) => {{
            let values = buffer
                .values
                .iter()
                .copied()
                .map($convert)
                .collect::<Vec<_>>();
            let array = ArrayD::from_shape_vec(IxDyn(&buffer.shape), values)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            Ok(array.into_pyarray(py).into_any())
        }};
    }
    match buffer.storage {
        Storage::Bool => query!(|v: Scalar| v.integer() != 0),
        Storage::Signed(8) => query!(|v: Scalar| v.integer() as i8),
        Storage::Signed(16) => query!(|v: Scalar| v.integer() as i16),
        Storage::Signed(32) => query!(|v: Scalar| v.integer() as i32),
        Storage::Signed(64) => query!(|v: Scalar| v.integer() as i64),
        Storage::Unsigned(8) => query!(|v: Scalar| v.integer() as u8),
        Storage::Unsigned(16) => query!(|v: Scalar| v.integer() as u16),
        Storage::Unsigned(32) => query!(|v: Scalar| v.integer() as u32),
        Storage::Unsigned(64) => query!(|v: Scalar| v.integer() as u64),
        Storage::Float(Precision::F16) => query!(|v: Scalar| if preserve {
            Float16::from_bits(
                matplotlib_gx_core::numeric::half_storage::pack_double(v.float().to_bits()).0,
            )
        } else {
            Float16::from_f64(v.float())
        }),
        Storage::Float(Precision::F32) => query!(|v: Scalar| if preserve {
            matplotlib_gx_core::numeric::float_storage::narrow_single_storage(v.float())
        } else {
            v.float() as f32
        }),
        Storage::Float(Precision::F64) => query!(|v: Scalar| v.float()),
        _ => Err(PyValueError::new_err("invalid integer color storage width")),
    }
}

pub(crate) fn write(py: Python<'_>, target: &Bound<'_, PyAny>, buffer: &Buffer) -> PyResult<()> {
    write_selected(py, target, buffer, None)
}
pub(crate) fn write_selected(
    py: Python<'_>,
    target: &Bound<'_, PyAny>,
    buffer: &Buffer,
    selected: Option<&[bool]>,
) -> PyResult<()> {
    if selected.is_some_and(|v| v.len() != buffer.values.len()) {
        return Err(PyValueError::new_err("color selection shape changed"));
    }
    if buffer.values.is_empty() {
        if !target
            .getattr("flags")?
            .getattr("writeable")?
            .extract::<bool>()?
        {
            return Err(PyValueError::new_err("output array is read-only"));
        }
        let shape = target.getattr("shape")?.extract::<Vec<usize>>()?;
        if shape != buffer.shape {
            return Err(PyValueError::new_err("color writeback shape changed"));
        }
        // Empty NumPy views may have zero strides on nonempty dimensions.
        // No mutable Rust view is needed when there are no elements to write.
        return Ok(());
    }

    if !target
        .getattr("dtype")?
        .getattr("isnative")?
        .extract::<bool>()?
        || !target
            .getattr("flags")?
            .getattr("aligned")?
            .extract::<bool>()?
    {
        // NumPy owns unaligned/byte-swapped writes; no typed Rust view is formed.
        let kwargs = pyo3::types::PyDict::new(py);
        if let Some(selected) = selected {
            let mask = Buffer {
                storage: Storage::Bool,
                shape: buffer.shape.clone(),
                values: selected
                    .iter()
                    .map(|v| Scalar::Integer(i128::from(*v)))
                    .collect(),
            };
            kwargs.set_item("where", query(py, &mask)?)?;
        }
        py.import("numpy")?
            .getattr("copyto")?
            .call((target, query(py, buffer)?), Some(&kwargs))?;
        return Ok(());
    }
    macro_rules! write {
        ($ty:ty,$convert:expr) => {
            if let Ok(mut target) = target.extract::<PyReadwriteArrayDyn<'_, $ty>>() {
                let mut target = target.as_array_mut();
                if target.shape() != buffer.shape {
                    return Err(PyValueError::new_err("color writeback shape changed"));
                }
                for (index, (output, value)) in target
                    .iter_mut()
                    .zip(buffer.values.iter().copied())
                    .enumerate()
                {
                    if selected.is_none_or(|v| v[index]) {
                        *output = ($convert)(value);
                    }
                }
                return Ok(());
            }
        };
    }
    write!(bool, |v: Scalar| v.integer() != 0);
    write!(i8, |v: Scalar| v.integer() as i8);
    write!(i16, |v: Scalar| v.integer() as i16);
    write!(i32, |v: Scalar| v.integer() as i32);
    write!(i64, |v: Scalar| v.integer() as i64);
    write!(u8, |v: Scalar| v.integer() as u8);
    write!(u16, |v: Scalar| v.integer() as u16);
    write!(u32, |v: Scalar| v.integer() as u32);
    write!(u64, |v: Scalar| v.integer() as u64);
    write!(Float16, |v: Scalar| Float16::from_f64(v.float()));
    write!(f32, |v: Scalar| v.float() as f32);
    write!(f64, |v: Scalar| v.float());
    Err(PyValueError::new_err("RGBA result storage is not writable"))
}

pub(crate) fn broadcast<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    shape: &[usize],
) -> PyResult<Bound<'py, PyAny>> {
    py.import("numpy")?
        .getattr("broadcast_to")?
        .call1((value, shape.to_vec()))
}

pub(crate) fn weak(value: &Bound<'_, PyAny>, other: Storage) -> PyResult<Buffer> {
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
