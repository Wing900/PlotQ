//! Tick selection declarations; transform ownership remains with the scale.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::axis::tick_selection;
use pyo3::{prelude::*, types::PyDict};

pub(crate) fn query<'py>(py: Python<'py>, d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    let operation: String = required(d, "operation")?.extract()?;
    let view: [f64; 2] = required(d, "view")?.extract()?;
    match operation.as_str() {
        "major_count" => {
            let major: Vec<f64> = required(d, "major")?.extract()?;
            result.set_item("count", tick_selection::unique_location_count(&major))?;
        }
        "minor" => {
            let minor: Vec<f64> = required(d, "minor")?.extract()?;
            let major: Vec<f64> = required(d, "major")?.extract()?;
            result.set_item(
                "indices",
                tick_selection::distinct_minor_indices(&minor, &major, view),
            )?;
        }
        "contains" => {
            let location: f64 = required(d, "location")?.extract()?;
            result.set_item("contains", tick_selection::contains_close(view, location))?;
        }
        "visible" => {
            let locations: Vec<Option<f64>> = required(d, "locations")?.extract()?;
            let indices = locations
                .into_iter()
                .enumerate()
                .filter_map(|(i, x)| {
                    x.filter(|x| tick_selection::contains_close(view, *x))
                        .map(|_| i)
                })
                .collect::<Vec<_>>();
            result.set_item("indices", indices)?;
        }
        "interval" => {
            result.set_item(
                "view",
                tick_selection::draw_interval(view, required(d, "automargin3d")?.extract()?),
            )?;
        }
        _ => return Err(value("unknown tick selection operation")),
    }
    Ok(result)
}
