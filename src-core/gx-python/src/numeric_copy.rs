//! Selected storage copies with explicit cast status and owned result publication.
use crate::numeric_array::{self, Scalar};
use matplotlib_gx_core::numeric::{
    Float16, Precision,
    diagnostics::{self, ErrorFlags},
    float_storage, half_storage,
};
use numpy::{
    IntoPyArray,
    ndarray::{ArrayD, IxDyn},
};
use pyo3::{exceptions::PyValueError, prelude::*};

/// Copy selected source elements after the declared broadcast, preserving raw bits.
#[pyfunction]
pub(crate) fn numeric_copy<'py>(
    py: Python<'py>,
    target: &Bound<'py, PyAny>,
    source: &Bound<'py, PyAny>,
    mask: &Bound<'py, PyAny>,
) -> PyResult<crate::numeric_operations::Query<'py>> {
    let mut values = Vec::new();
    let declaration = numeric_array::visit(target, |v| {
        values.push(v);
        Ok(())
    })?;
    let mut source_values = Vec::new();
    let source_declaration = numeric_array::visit(source, |v| {
        source_values.push(v);
        Ok(())
    })?;
    let mut selected = Vec::new();
    let mask_declaration = numeric_array::visit(mask, |v| {
        selected.push(v.integer()? != 0);
        Ok(())
    })?;
    if declaration.shape != source_declaration.shape || declaration.shape != mask_declaration.shape
    {
        return Err(PyValueError::new_err(
            "selected copy requires broadcast shapes",
        ));
    }
    let precision = declaration
        .precision()
        .ok_or_else(|| PyValueError::new_err("selected copy requires float target"))?;
    let mut flags = ErrorFlags::NONE;
    for ((target, source), selected) in values.iter_mut().zip(source_values).zip(selected) {
        if !selected {
            continue;
        }
        *target = match precision {
            Precision::F16 => {
                let (bits, status) = match source {
                    Scalar::Half(v) => (v.to_bits(), ErrorFlags::NONE),
                    Scalar::Single(v) => half_storage::pack(v.to_bits()),
                    _ => half_storage::pack_double(source.arithmetic_float().to_bits()),
                };
                flags = flags.union(status);
                Scalar::Half(Float16::from_bits(bits))
            }
            Precision::F32 => match source {
                Scalar::Half(v) => {
                    Scalar::Single(f32::from_bits(half_storage::expand(v.to_bits())))
                }
                Scalar::Single(v) => Scalar::Single(v),
                _ => {
                    let cast = diagnostics::cast_float(source.arithmetic_float(), precision);
                    flags = flags.union(cast.flags);
                    Scalar::Single(cast.value as f32)
                }
            },
            Precision::F64 => match source {
                Scalar::Single(v) => {
                    let cast = float_storage::cast_single(v);
                    flags = flags.union(cast.flags);
                    Scalar::Double(cast.value)
                }
                _ => Scalar::Double(source.arithmetic_float()),
            },
        };
    }
    macro_rules! output {
        ($variant:ident, $ty:ty) => {{
            let mut typed = Vec::<$ty>::with_capacity(values.len());
            for value in values {
                if let Scalar::$variant(value) = value {
                    typed.push(value)
                } else {
                    return Err(PyValueError::new_err("inconsistent selected-copy storage"));
                }
            }
            let result = ArrayD::from_shape_vec(IxDyn(&declaration.shape), typed)
                .map_err(|e| PyValueError::new_err(e.to_string()))?;
            Ok((
                result.into_pyarray(py).into_any(),
                ("cast", flags.bits(), 0),
            ))
        }};
    }
    match precision {
        Precision::F16 => output!(Half, Float16),
        Precision::F32 => output!(Single, f32),
        Precision::F64 => output!(Double, f64),
    }
}
