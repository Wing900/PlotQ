//! Stateless standard layout declarations over measured text and path products.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::axes::{
    TickDirection,
    layout::{Box2, Side, standard::*},
};
use pyo3::{prelude::*, types::PyDict};

fn bounds(values: [f64; 4]) -> Box2 {
    Box2::new(values[0], values[1], values[2], values[3])
}
fn boxes(d: &Bound<'_, PyDict>, name: &str) -> PyResult<Vec<Box2>> {
    Ok(required(d, name)?
        .extract::<Vec<[f64; 4]>>()?
        .into_iter()
        .map(bounds)
        .collect())
}
fn side(name: &str) -> PyResult<Side> {
    match name {
        "bottom" => Ok(Side::Bottom),
        "top" => Ok(Side::Top),
        "left" => Ok(Side::Left),
        "right" => Ok(Side::Right),
        _ => Err(value("unknown standard axis side")),
    }
}

pub(crate) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    let operation: String = required(d, "operation")?.extract()?;
    match operation.as_str() {
        "furniture" => {
            let primary = boxes(d, "primary")?;
            let secondary = boxes(d, "secondary")?;
            let aligned_primary = boxes(d, "aligned_primary")?;
            let aligned_secondary = boxes(d, "aligned_secondary")?;
            let side_name: String = required(d, "side")?.extract()?;
            let output = axis_furniture(AxisFurnitureRequest {
                label_side: side(&side_name)?,
                automatic_label: required(d, "automatic_label")?.extract()?,
                label_position: required(d, "label_position")?.extract()?,
                offset_position: required(d, "offset_position")?.extract()?,
                axes: bounds(required(d, "axes")?.extract()?),
                label_spine: bounds(required(d, "label_spine")?.extract()?),
                outline: required(d, "outline")?
                    .extract::<Option<[f64; 4]>>()?
                    .map(bounds),
                aligned_primary: &aligned_primary,
                aligned_secondary: &aligned_secondary,
                primary: &primary,
                secondary: &secondary,
                offset_at_top: required(d, "offset_at_top")?.extract()?,
                label_pad_pt: required(d, "label_pad_pt")?.extract()?,
                offset_pad_pt: required(d, "offset_pad_pt")?.extract()?,
                dpi: required(d, "dpi")?.extract()?,
            });
            result.set_item("label_position", output.label_position)?;
            result.set_item("offset_position", output.offset_position)?;
        }
        "spine" => {
            let declarations = required(d, "ticks")?.extract::<Vec<(f64, String, bool, bool)>>()?;
            let ticks = declarations
                .into_iter()
                .map(|(size_pt, direction, primary_visible, secondary_visible)| {
                    let direction = match direction.as_str() {
                        "in" => TickDirection::In,
                        "out" => TickDirection::Out,
                        "inout" => TickDirection::InOut,
                        _ => return Err(value("unknown tick direction")),
                    };
                    Ok(SpineTick {
                        size_pt,
                        direction,
                        primary_visible,
                        secondary_visible,
                    })
                })
                .collect::<PyResult<Vec<_>>>()?;
            let side_name: String = required(d, "side")?.extract()?;
            let b = spine_extent(
                bounds(required(d, "base")?.extract()?),
                side(&side_name)?,
                required(d, "dpi")?.extract()?,
                required(d, "axis_visible")?.extract()?,
                &ticks,
            );
            result.set_item("bounds", [b.min_x, b.min_y, b.max_x, b.max_y])?;
        }
        "title_top" => {
            let tops = required(d, "tops")?.extract::<Vec<f64>>()?;
            result.set_item("top", tops.into_iter().fold(f64::NEG_INFINITY, f64::max))?;
        }
        "title_collision" => {
            let title = required(d, "title")?
                .extract::<Option<[f64; 4]>>()?
                .map(bounds);
            result.set_item(
                "top",
                title_collision_top(
                    required(d, "top")?.extract()?,
                    title,
                    bounds(required(d, "offset")?.extract()?),
                ),
            )?;
        }
        "title_raise" => {
            result.set_item(
                "position",
                title_raise_position(
                    required(d, "top")?.extract()?,
                    required(d, "bottom")?.extract()?,
                    required(d, "inverse_axes_y")?.extract()?,
                    required(d, "correction")?.extract()?,
                ),
            )?;
        }
        "align_titles" => {
            result.set_item(
                "positions",
                align_title_positions(required(d, "positions")?.extract()?),
            )?;
        }
        _ => return Err(value("unknown standard layout operation")),
    }
    Ok(result)
}
