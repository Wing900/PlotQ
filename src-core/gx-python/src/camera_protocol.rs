//! Shared CPU camera declaration parser.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::camera3d::{Camera3dRequest, Projection3d};
use pyo3::{prelude::*, types::PyDict};
pub(crate) fn camera(d: &Bound<'_, PyDict>) -> PyResult<Camera3dRequest> {
    let projection: String = required(d, "projection")?.extract()?;
    let (box_aspect, zoom) = if let Some(aspect) = d.get_item("normalized_box_aspect")? {
        if d.contains("zoom")? || d.contains("box_aspect")? {
            return Err(value("ambiguous camera aspect declaration"));
        }
        let aspect: [f64; 3] = aspect.extract()?;
        let zoom = matplotlib_gx_core::solve::camera3d::zoom_from_box_aspect(aspect)
            .map_err(|e| value(format!("camera aspect: {e:?}")))?;
        (aspect, zoom)
    } else {
        (
            required(d, "box_aspect")?.extract()?,
            required(d, "zoom")?.extract()?,
        )
    };

    Ok(Camera3dRequest {
        limits: required(d, "limits")?.extract()?,
        box_aspect,
        zoom,
        elev_deg: required(d, "elev")?.extract()?,
        azim_deg: required(d, "azim")?.extract()?,
        roll_deg: d
            .get_item("roll")?
            .map(|v| v.extract())
            .transpose()?
            .unwrap_or(0.),
        distance: required(d, "distance")?.extract()?,
        projection: match projection.as_str() {
            "ortho" => Projection3d::Orthographic,
            "persp" => Projection3d::Perspective {
                focal_length: d
                    .get_item("focal_length")?
                    .map(|v| v.extract())
                    .transpose()?
                    .unwrap_or(1.),
            },
            _ => return Err(value("unsupported projection")),
        },
    })
}

pub(crate) fn standard_camera(
    d: &Bound<'_, PyDict>,
) -> PyResult<matplotlib_gx_core::solve::camera3d::standard::StandardCamera3dRequest> {
    use matplotlib_gx_core::solve::camera3d::standard::StandardCamera3dRequest;
    let camera = camera(d)?;
    let scales = scales(d)?;
    Ok(StandardCamera3dRequest {
        limits: camera.limits,
        scales,
        stored_box_aspect: camera.box_aspect,
        vertical_axis: required(d, "vertical_axis")?.extract()?,
        angles: [camera.elev_deg, camera.azim_deg, camera.roll_deg],
        distance: camera.distance,
        projection: camera.projection,
    })
}

pub(crate) fn scales(
    d: &Bound<'_, PyDict>,
) -> PyResult<[matplotlib_gx_core::solve::scale::builtin::BuiltinTransform; 3]> {
    use matplotlib_gx_core::solve::scale::{Scale, builtin::BuiltinTransform};
    let values = required(d, "scales")?.cast_into::<pyo3::types::PyList>()?;
    if values.len() != 3 {
        return Err(value("expected three camera scales"));
    }
    let mut scales = [BuiltinTransform::Separable(Scale::Linear); 3];
    for (index, item) in values.iter().enumerate() {
        let item = item.cast_into::<PyDict>()?;
        let kind: String = required(&item, "kind")?.extract()?;
        scales[index] = match kind.as_str() {
            "linear" | "user_transformed" => BuiltinTransform::Separable(Scale::Linear),
            "log" => BuiltinTransform::Separable(
                Scale::log(required(&item, "base")?.extract()?).map_err(value)?,
            ),
            "symlog" => BuiltinTransform::SymLog {
                base: required(&item, "base")?.extract()?,
                threshold: required(&item, "linthresh")?.extract()?,
                linear_scale: required(&item, "linscale")?.extract()?,
            },
            "asinh" => BuiltinTransform::Asinh {
                width: required(&item, "linear_width")?.extract()?,
            },
            "logit" => BuiltinTransform::Logit,
            _ => {
                return Err(value(
                    "camera scale requires a native transform declaration",
                ));
            }
        };
    }
    Ok(scales)
}
