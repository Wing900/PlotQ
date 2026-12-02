//! Stateless aspect declaration stages; no render dirtiness or range cache.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::{AxisRange, aspect::*};
use pyo3::{prelude::*, types::PyDict};

pub(crate) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let operation: String = required(d, "operation")?.extract()?;
    let position: [f64; 4] = required(d, "position")?.extract()?;
    let figure: [f64; 2] = required(d, "figure_size")?.extract()?;
    let adjustable: String = required(d, "adjustable")?.extract()?;
    let scales = crate::scale_protocol::scales::<2>(d)?;
    let clips: [bool; 2] = required(d, "clip")?.extract()?;
    let raw: [[f64; 2]; 2] = required(d, "view")?.extract()?;
    let transform = |index: usize, pair: [f64; 2]| -> PyResult<[f64; 2]> {
        Ok([
            scales[index]
                .forward_data(pair[0], clips[index])
                .map_err(value)?,
            scales[index]
                .forward_data(pair[1], clips[index])
                .map_err(value)?,
        ])
    };
    let transformed = [transform(0, raw[0])?, transform(1, raw[1])?];
    let ranges = transformed.map(|v| AxisRange::new(v[0], v[1]).map_err(value));
    let [x, y] = ranges;
    let request = AspectRequest {
        position: AxesBox {
            left: position[0],
            bottom: position[1],
            width: position[2],
            height: position[3],
        },
        figure_aspect: figure[1] / figure[0],
        data_aspect: required(d, "aspect")?.extract()?,
        box_aspect: required(d, "box_aspect")?.extract()?,
        anchor: required(d, "anchor")?.extract()?,
        adjustable: match adjustable.as_str() {
            "box" => Adjustable::Box,
            "datalim" => Adjustable::DataLimits,
            _ => return Err(value("invalid adjustable")),
        },
        view: [x?, y?],
        data: [None; 2],
        shared: required(d, "shared")?.extract()?,
        twinned: required(d, "twinned")?.extract()?,
        autoscale: required(d, "autoscale")?.extract()?,
    };
    let output = PyDict::new(py);
    let solution = match operation.as_str() {
        "prepare" => prepare_aspect(request).map_err(value)?,
        "probe" => {
            output.set_item("requires_data", requires_data(request).map_err(value)?)?;
            prepare_aspect(request).map_err(value)?
        }
        "solve" => {
            let data: [[f64; 2]; 2] = required(d, "data")?.extract()?;
            let data = [transform(0, data[0])?, transform(1, data[1])?];
            solve_aspect_with_data_spans(request, data.map(|v| v[1] - v[0])).map_err(value)?
        }
        _ => return Err(value("invalid aspect operation")),
    };
    let p = solution.position;
    output.set_item("position", [p.left, p.bottom, p.width, p.height])?;
    output.set_item("fixed_limit_overridden", solution.fixed_limit_overridden)?;
    let changed = (0..2).find(|&index| solution.view[index] != request.view[index]);
    output.set_item("changed_axis", changed)?;
    if let Some(index) = changed {
        let (low, high) = solution.view[index].sorted();
        output.set_item(
            "limits",
            [
                scales[index].inverse(low).map_err(value)?,
                scales[index].inverse(high).map_err(value)?,
            ],
        )?;
    }
    Ok(output)
}
