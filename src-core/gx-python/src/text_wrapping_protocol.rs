//! Renderer callback bridge for native wrapping and pure boundary geometry.
use crate::protocol::{required, value};
use matplotlib_gx_core::text::{line_layout::HorizontalAlignment, wrapping};
use pyo3::{exceptions::PyMemoryError, prelude::*, types::PyDict};

pub(crate) fn wrap(text: &str, width: f64, measure: &Bound<'_, PyAny>) -> PyResult<String> {
    wrapping::wrap_text(text, width, |candidate| {
        measure.call1((candidate,))?.extract::<f64>()
    })
    .map_err(|error| match error {
        wrapping::WrapError::Measurement(error) => error,
        wrapping::WrapError::Allocation => PyMemoryError::new_err("text wrap allocation failed"),
    })
}

#[pyfunction]
pub(crate) fn text_wrap_geometry(d: &Bound<'_, PyDict>) -> PyResult<f64> {
    let operation: String = required(d, "operation")?.extract()?;
    match operation.as_str() {
        "distance" => Ok(wrapping::distance_to_box(
            required(d, "angle")?.extract()?,
            required(d, "position")?.extract()?,
            required(d, "bounds")?.extract()?,
        )),
        "opposite" => Ok((180. + required(d, "angle")?.extract::<f64>()?).rem_euclid(360.)),
        "ceil" => Ok(required(d, "width")?.extract::<f64>()?.ceil()),
        "width" => {
            let alignment = match required(d, "alignment")?.extract::<String>()?.as_str() {
                "left" => HorizontalAlignment::Left,
                "right" => HorizontalAlignment::Right,
                "center" => HorizontalAlignment::Center,
                _ => return Err(value("unknown wrap alignment")),
            };
            Ok(wrapping::available_width(
                required(d, "left")?.extract()?,
                required(d, "right")?.extract()?,
                alignment,
            ))
        }
        _ => Err(value("unknown wrap geometry operation")),
    }
}
