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
