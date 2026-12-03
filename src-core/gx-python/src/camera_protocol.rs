//! Shared CPU camera declaration parser.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::camera3d::{Camera3dRequest, Projection3d};
use pyo3::{prelude::*, types::PyDict};
pub(crate) fn camera(d: &Bound<'_, PyDict>) -> PyResult<Camera3dRequest> {
    Ok(camera_parts(d)?.0)
}

pub(crate) fn camera_input(
    d: &Bound<'_, PyDict>,
) -> PyResult<matplotlib_gx_core::model::figure::cameras::CameraInput> {
    let (request, normalized) = camera_parts(d)?;
    let stored_box_aspect = if normalized {
        request.box_aspect
    } else {
        matplotlib_gx_core::solve::camera3d::standard::normalize_box_aspect(
            Some(request.box_aspect),
            request.zoom,
            2,
        )
        .map_err(|e| value(format!("camera aspect: {e:?}")))?
    };
    Ok(matplotlib_gx_core::model::figure::cameras::CameraInput {
        request,
        stored_box_aspect,
    })
}

fn camera_parts(d: &Bound<'_, PyDict>) -> PyResult<(Camera3dRequest, bool)> {
    let projection: String = required(d, "projection")?.extract()?;
    let (box_aspect, zoom, normalized) =
        if let Some(aspect) = d.get_item("normalized_box_aspect")? {
            if d.contains("zoom")? || d.contains("box_aspect")? {
                return Err(value("ambiguous camera aspect declaration"));
            }
            let aspect: [f64; 3] = aspect.extract()?;
            let zoom = matplotlib_gx_core::solve::camera3d::zoom_from_box_aspect(aspect)
                .map_err(|e| value(format!("camera aspect: {e:?}")))?;
            (aspect, zoom, true)
        } else {
            let aspect = required(d, "box_aspect")?.extract()?;
            let zoom = required(d, "zoom")?.extract()?;
            (aspect, zoom, false)
        };

    Ok((
        Camera3dRequest {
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
        },
        normalized,
    ))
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
    crate::scale_protocol::scales(d)
}
