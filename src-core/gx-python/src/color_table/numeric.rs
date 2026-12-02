//! Typed real ndarray declarations and explicit query/writeback boundaries.
use matplotlib_gx_core::color::{
    Float16, Precision,
    typed::{Buffer, Operation, Scalar, Storage, TypedError},
};
use numpy::{
    IntoPyArray, PyReadonlyArrayDyn, PyReadwriteArrayDyn,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{
    exceptions::{PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
};

pub(super) fn error(py: Python<'_>, error: TypedError) -> PyErr {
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

pub(super) fn array<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    py.import("numpy")?.getattr("asarray")?.call1((value,))
}

pub(super) fn read(value: &Bound<'_, PyAny>) -> PyResult<Buffer> {
    let dtype = value.getattr("dtype")?;
    if !dtype.getattr("isnative")?.extract::<bool>()? {
        let native = dtype.call_method1("newbyteorder", ("=",))?;
        return read(&value.call_method1("astype", (native,))?);
    }
    macro_rules! read {
        ($ty:ty,$storage:expr,$convert:expr) => {
            if let Ok(values) = value.extract::<PyReadonlyArrayDyn<'_, $ty>>() {
                let values = values.as_array();
                return Ok(Buffer {
                    storage: $storage,
                    shape: values.shape().to_vec(),
                    values: values.iter().copied().map($convert).collect(),
                });
            }
        };
    }
    read!(bool, Storage::Bool, |v| Scalar::Integer(i128::from(v)));
    read!(i8, Storage::Signed(8), |v| Scalar::Integer(i128::from(v)));
    read!(i16, Storage::Signed(16), |v| Scalar::Integer(i128::from(v)));
    read!(i32, Storage::Signed(32), |v| Scalar::Integer(i128::from(v)));
    read!(i64, Storage::Signed(64), |v| Scalar::Integer(i128::from(v)));
    read!(u8, Storage::Unsigned(8), |v| Scalar::Integer(i128::from(v)));
    read!(u16, Storage::Unsigned(16), |v| Scalar::Integer(i128::from(
        v
    )));
    read!(u32, Storage::Unsigned(32), |v| Scalar::Integer(i128::from(
        v
    )));
    read!(u64, Storage::Unsigned(64), |v| Scalar::Integer(i128::from(
        v
    )));
    read!(Float16, Storage::Float(Precision::F16), |v: Float16| {
        Scalar::Float(v.to_f64())
    });
    read!(f32, Storage::Float(Precision::F32), |v| Scalar::Float(
        f64::from(v)
    ));
    read!(f64, Storage::Float(Precision::F64), Scalar::Float);
    Err(PyTypeError::new_err(
        "color declaration requires a real numeric ndarray",
    ))
}

pub(super) fn query<'py>(py: Python<'py>, buffer: &Buffer) -> PyResult<Bound<'py, PyAny>> {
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
        Storage::Float(Precision::F16) => query!(|v: Scalar| Float16::from_f64(v.float())),
        Storage::Float(Precision::F32) => query!(|v: Scalar| v.float() as f32),
        Storage::Float(Precision::F64) => query!(|v: Scalar| v.float()),
        _ => Err(PyValueError::new_err("invalid integer color storage width")),
    }
}

pub(super) fn write(py: Python<'_>, target: &Bound<'_, PyAny>, buffer: &Buffer) -> PyResult<()> {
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
    {
        // Explicit byte-order conversion at the mutable ndarray boundary.
        py.import("numpy")?
            .getattr("copyto")?
            .call1((target, query(py, buffer)?))?;
        return Ok(());
    }
    macro_rules! write {
        ($ty:ty,$convert:expr) => {
            if let Ok(mut target) = target.extract::<PyReadwriteArrayDyn<'_, $ty>>() {
                let mut target = target.as_array_mut();
                if target.shape() != buffer.shape {
                    return Err(PyValueError::new_err("color writeback shape changed"));
                }
                for (output, value) in target.iter_mut().zip(buffer.values.iter().copied()) {
                    *output = ($convert)(value);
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

pub(super) fn broadcast<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
    shape: &[usize],
) -> PyResult<Bound<'py, PyAny>> {
    py.import("numpy")?
        .getattr("broadcast_to")?
        .call1((value, shape.to_vec()))
}
