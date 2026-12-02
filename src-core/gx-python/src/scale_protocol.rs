//! Shared native scale declarations for camera, range, and layout queries.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::scale::{Scale, builtin::BuiltinTransform};
use pyo3::{prelude::*, types::PyDict};

pub(crate) fn scale(d: &Bound<'_, PyDict>) -> PyResult<BuiltinTransform> {
    let kind: String = required(d, "kind")?.extract()?;
    Ok(match kind.as_str() {
        "linear" | "user_transformed" => BuiltinTransform::Separable(Scale::Linear),
        "log" => {
            BuiltinTransform::Separable(Scale::log(required(d, "base")?.extract()?).map_err(value)?)
        }
        "symlog" => BuiltinTransform::SymLog {
            base: required(d, "base")?.extract()?,
            threshold: required(d, "linthresh")?.extract()?,
            linear_scale: required(d, "linscale")?.extract()?,
        },
        "asinh" => BuiltinTransform::Asinh {
            width: required(d, "linear_width")?.extract()?,
        },
        "logit" => BuiltinTransform::Logit,
        _ => return Err(value("scale requires a native transform declaration")),
    })
}

pub(crate) fn scales<const N: usize>(d: &Bound<'_, PyDict>) -> PyResult<[BuiltinTransform; N]> {
    let values = required(d, "scales")?.cast_into::<pyo3::types::PyList>()?;
    if values.len() != N {
        return Err(value(format!("expected {N} scales")));
    }
    let mut result = [BuiltinTransform::Separable(Scale::Linear); N];
    for (output, item) in result.iter_mut().zip(values.iter()) {
        *output = scale(&item.cast_into::<PyDict>()?)?;
    }
    Ok(result)
}
