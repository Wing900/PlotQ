//! CPU navigation proposals; all Artist mutation/callback ordering stays at the facade boundary.
use crate::{
    camera_protocol,
    protocol::{required, value, view_id},
};
use matplotlib_gx_core::{
    interaction::navigation3d::*,
    solve::scale::{Scale, builtin::BuiltinTransform},
};
use pyo3::{prelude::*, types::PyDict};

fn limits(d: &Bound<'_, PyDict>, scales: [BuiltinTransform; 3]) -> PyResult<[[f64; 2]; 3]> {
    let mut result: [[f64; 2]; 3] = required(d, "limits")?.extract()?;
    for (range, scale) in result.iter_mut().zip(scales) {
        for endpoint in range {
            *endpoint = scale.forward(*endpoint).map_err(value)?;
        }
    }
    Ok(result)
}
fn restore(
    mut limits: [[f64; 2]; 3],
    scales: [BuiltinTransform; 3],
    minimum: [f64; 3],
) -> PyResult<[[f64; 2]; 3]> {
    for ((range, scale), minimum) in limits.iter_mut().zip(scales).zip(minimum) {
        for endpoint in range.iter_mut() {
            *endpoint = scale.inverse(*endpoint).map_err(value)?;
        }
        *range = scale.limit_range(*range, minimum);
    }
    Ok(limits)
}
fn point(d: &Bound<'_, PyDict>, pixel: [f64; 2], inverse: bool) -> PyResult<[f64; 2]> {
    let bounds: [f64; 4] = required(d, "bbox")?.extract()?;
    let projected: [f64; 4] = required(d, "projected")?.extract()?;
    viewport_point(pixel, bounds, projected, inverse).map_err(value)
}

pub(crate) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let operation: String = required(d, "operation")?.extract()?;
    let result = PyDict::new(py);
    if operation == "event_bounds" {
        let bounds = matplotlib_gx_core::solve::bounds::transformed_corners(
            required(d, "original")?.extract()?,
            required(d, "transformed")?.extract()?,
            required(d, "masked")?.extract()?,
        );
        result.set_item("bounds", bounds)?;
        return Ok(result);
    }
    if operation == "event_point" {
        let scales = camera_protocol::scales(d)?;
        let limits = limits(d, scales)?;
        let bbox: [f64; 4] = required(d, "bbox")?.extract()?;
        let pixel: [f64; 2] = required(d, "point")?.extract()?;
        let mut location = viewport_point(
            pixel,
            bbox,
            [limits[0][0], limits[1][0], limits[0][1], limits[1][1]],
            true,
        )
        .map_err(value)?;
        for (coordinate, scale) in location.iter_mut().zip(scales) {
            *coordinate = scale.inverse(*coordinate).map_err(value)?;
        }
        result.set_item("point", location)?;
        return Ok(result);
    }
    if operation == "project" || operation == "unproject" {
        result.set_item(
            "point",
            point(
                d,
                required(d, "point")?.extract()?,
                operation == "unproject",
            )?,
        )?;
        return Ok(result);
    }
    if operation == "rectangle" {
        let mode: String = required(d, "mode")?.extract()?;
        let constraint = match mode.as_str() {
            "x" => AxisConstraint::X,
            "y" => AxisConstraint::Y,
            _ => AxisConstraint::Both,
        };
        let direction: String = required(d, "direction")?.extract()?;
        let rectangle = rectangle_zoom(
            required(d, "selection")?.extract()?,
            required(d, "bbox")?.extract()?,
            constraint,
            direction == "out",
        )
        .map_err(value)?;
        result.set_item("center", rectangle.center)?;
        result.set_item("axes_center", rectangle.axes_center)?;
        result.set_item("factor", rectangle.factor)?;
        return Ok(result);
    }
    if operation == "pan_coordinates" {
        let current = point(d, required(d, "pixel")?.extract()?, true)?;
        let previous = point(d, required(d, "previous_pixel")?.extract()?, true)?;
        let mut delta = [current[0] - previous[0], current[1] - previous[1]];
        let key: String = required(d, "key")?.extract()?;
        if key == "x" {
            delta[1] = 0.;
        } else if key == "y" {
            delta[0] = 0.;
        }
        result.set_item("position", current)?;
        result.set_item("delta", delta)?;
        result.set_item("changed", delta != [0.; 2])?;
        return Ok(result);
    }
    let scales = camera_protocol::scales(d)?;
    let minimum: [f64; 3] = required(d, "minpos")?.extract()?;
    if operation == "inverse_limits" {
        result.set_item(
            "limits",
            restore(required(d, "limits")?.extract()?, scales, minimum)?,
        )?;
        return Ok(result);
    }
    let limits = limits(d, scales)?;
    if operation == "camera_location" || operation == "pane" {
        use matplotlib_gx_core::solve::camera3d::pane::{camera_location, pane_intersection};
        let basis: [[f64; 3]; 3] = required(d, "basis")?.extract()?;
        let focal: f64 = required(d, "focal_length")?.extract()?;
        let eye = camera_location(
            limits,
            basis[2],
            required(d, "distance")?.extract()?,
            required(d, "box_aspect")?.extract()?,
            focal,
        )
        .map_err(|e| value(format!("camera location: {e:?}")))?;
        if operation == "camera_location" {
            result.set_item("point", eye)?;
        } else {
            let (mut location, index) = pane_intersection(
                required(d, "matrix")?.extract()?,
                required(d, "inverse_matrix")?.extract()?,
                limits,
                required(d, "bounds_reversed")?.extract()?,
                eye,
                required(d, "point")?.extract()?,
                focal,
            )
            .map_err(|e| value(format!("pane query: {e:?}")))?;
            for (coordinate, scale) in location.iter_mut().zip(scales) {
                *coordinate = scale.inverse(*coordinate).map_err(value)?;
            }
            result.set_item("point", location)?;
            result.set_item("pane", index)?;
        }
        return Ok(result);
    }
    let linear = [Scale::Linear; 3];
    let proposed = match operation.as_str() {
        "scale" => {
            Some(scale_limits(limits, linear, required(d, "factors")?.extract()?).map_err(value)?)
        }
        "zoom" => Some(
            zoom_in_view_basis(
                limits,
                linear,
                required(d, "basis")?.extract()?,
                required(d, "factors")?.extract()?,
                required(d, "equal_axes")?.extract()?,
            )
            .map_err(value)?,
        ),
        "wheel" => wheel_zoom(limits, linear, required(d, "step")?.extract()?).map_err(value)?,
        "pan_delta" => Some(
            pan(PanRequest {
                limits,
                scales: linear,
                basis: required(d, "basis")?.extract()?,
                box_aspect: required(d, "box_aspect")?.extract()?,
                distance: required(d, "distance")?.extract()?,
                delta: required(d, "delta")?.extract()?,
                constraint: AxisConstraint::Both,
            })
            .map_err(value)?,
        ),
        "motion" => {
            let id = view_id(&required(d, "view")?)?;
            let button: Option<u8> = required(d, "button")?.extract()?;
            let previous: [f64; 2] = required(d, "previous")?.extract()?;
            let current: Option<[f64; 2]> = required(d, "position")?.extract()?;
            let rotate: Vec<u8> = required(d, "rotate_buttons")?.extract()?;
            let pan_buttons: Vec<u8> = required(d, "pan_buttons")?.extract()?;
            let zoom: Vec<u8> = required(d, "zoom_buttons")?.extract()?;
            let style: String = required(d, "style")?.extract()?;
            let style = match style.as_str() {
                "azel" => RotationStyle::Azel,
                "trackball" => RotationStyle::Trackball,
                "sphere" => RotationStyle::Sphere,
                "arcball" => RotationStyle::Arcball,
                _ => return Err(value("unknown rotation style")),
            };
            let context = NavigationContext {
                view: id,
                target_generation: 1,
                has_matrix: required(d, "has_matrix")?.extract()?,
                toolbar_active: required(d, "toolbar_active")?.extract()?,
                angles: required(d, "angles")?.extract()?,
                limits,
                scales: linear,
                basis: required(d, "basis")?.extract()?,
                box_aspect: required(d, "box_aspect")?.extract()?,
                distance: required(d, "distance")?.extract()?,
                pseudo_size: required(d, "pseudo_size")?.extract()?,
                rotation: RotationPolicy {
                    style,
                    size: required(d, "trackball_size")?.extract()?,
                    border: required(d, "trackball_border")?.extract()?,
                    snap_degrees: required(d, "snap_degrees")?.extract()?,
                },
                buttons: MouseBindings {
                    rotate: &rotate,
                    pan: &pan_buttons,
                    zoom: &zoom,
                },
            };
            let mut state = GestureState::from_declared_capture(id, 1, button, previous);
            let in_axes: bool = required(d, "in_axes")?.extract()?;
            let pan_position = if pan_buttons.iter().any(|b| Some(*b) == button) {
                Some(point(d, required(d, "pixel")?.extract()?, true)?)
            } else {
                None
            };
            let outcome = state
                .handle(
                    GestureEvent::Motion {
                        sequence: 1,
                        in_axes: in_axes.then_some(id),
                        position: current,
                        pan_position,
                        control: required(d, "control")?.extract()?,
                    },
                    &context,
                )
                .map_err(value)?;
            result.set_item("draw_idle", outcome.draw_idle)?;
            result.set_item("position", state.previous())?;
            match outcome.proposal {
                Some(NavigationProposal::Orbit {
                    angles, ambiguous, ..
                }) => {
                    result.set_item("angles", angles)?;
                    result.set_item("ambiguous", ambiguous)?;
                    None
                }
                Some(NavigationProposal::Limits(limits)) => Some(limits),
                None => None,
            }
        }
        _ => return Err(value("unknown navigation operation")),
    };
    if let Some(limits) = proposed {
        result.set_item("limits", restore(limits, scales, minimum)?)?;
    }
    Ok(result)
}
