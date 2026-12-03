//! Typed component transport for resident LUT stages.
use super::*;
use matplotlib_gx_core::{
    color::array::values::Array,
    numeric::{Precision, float_storage},
};
use numpy::{
    Complex32, Complex64, IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};

pub(super) fn read(value: &Bound<'_, PyAny>) -> PyResult<Array> {
    let kind: String = value.getattr("dtype")?.getattr("kind")?.extract()?;
    if kind != "c" {
        return Ok(numeric::read_preserving_nan(value)?.into());
    }
    let mut real = Vec::new();
    let mut imaginary = Vec::new();
    let declaration = crate::numeric_array::visit_complex(value, |v| {
        real.push(matplotlib_gx_core::color::typed::Scalar::Float(
            v.real.float_preserving_nan(),
        ));
        imaginary.push(v.imaginary.float_preserving_nan());
        Ok(())
    })?;
    Array::complex(
        Buffer {
            storage: Storage::Float(if declaration.bytes == 8 {
                Precision::F32
            } else {
                Precision::F64
            }),
            shape: declaration.shape,
            values: real,
        },
        imaginary,
    )
    .map_err(|e| numeric::error(value.py(), e))
}

pub(super) fn query<'py>(py: Python<'py>, values: &Array) -> PyResult<Bound<'py, PyAny>> {
    let Some(imaginary) = values.imaginary() else {
        return numeric::query_preserving_nan(py, values.real());
    };
    let real = values.real();
    if real.storage == Storage::Float(Precision::F32) {
        let recover = float_storage::narrow_single_storage;
        let values = real
            .values
            .iter()
            .zip(imaginary)
            .map(|(r, i)| Complex32::new(recover(r.float()), recover(*i)))
            .collect();
        Ok(ArrayD::from_shape_vec(IxDyn(&real.shape), values)
            .map_err(|e| PyValueError::new_err(e.to_string()))?
            .into_pyarray(py)
            .into_any())
    } else {
        let values = real
            .values
            .iter()
            .zip(imaginary)
            .map(|(r, i)| Complex64::new(r.float(), *i))
            .collect();
        Ok(ArrayD::from_shape_vec(IxDyn(&real.shape), values)
            .map_err(|e| PyValueError::new_err(e.to_string()))?
            .into_pyarray(py)
            .into_any())
    }
}

pub(super) fn concatenate(py: Python<'_>, arrays: [&Array; 3]) -> PyResult<Array> {
    for (index, array) in arrays.iter().enumerate().skip(1) {
        if array.real().shape.len() != arrays[0].real().shape.len() {
            return Err(PyValueError::new_err(format!(
                "all the input arrays must have same number of dimensions, but the array at index 0 has {} dimension(s) and the array at index {index} has {} dimension(s)",
                arrays[0].real().shape.len(),
                array.real().shape.len()
            )));
        }
    }
    if arrays
        .iter()
        .any(|v| v.real().shape.len() != 1 || v.real().storage != Storage::Float(Precision::F64))
    {
        return Err(numeric::error(py, TypedError::Shape));
    }
    let real = arrays
        .iter()
        .flat_map(|v| v.real().values.iter().copied())
        .collect::<Vec<_>>();
    let real = Buffer {
        storage: Storage::Float(Precision::F64),
        shape: vec![real.len()],
        values: real,
    };
    if arrays.iter().any(|v| v.is_complex()) {
        let imaginary = arrays
            .iter()
            .flat_map(|v| (0..v.real().values.len()).map(|index| v.value(index).imaginary))
            .collect();
        Array::complex(real, imaginary).map_err(|e| numeric::error(py, e))
    } else {
        Ok(real.into())
    }
}
