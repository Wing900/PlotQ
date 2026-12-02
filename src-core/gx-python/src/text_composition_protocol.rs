//! Pure public Text layout composition over renderer-owned measurements.
use crate::protocol::{required, value};
use matplotlib_gx_core::text::line_layout::{FontHeight, LineMeasurement, compose_lines};
use pyo3::{prelude::*, types::PyDict};
pub(crate) type CompositionOutput = ([f64; 4], Vec<(f64, f64, f64, f64, f64)>, [f64; 2], [f64; 2]);

pub(crate) fn query(d: &Bound<'_, PyDict>) -> PyResult<CompositionOutput> {
    let lines: Vec<[f64; 3]> = required(d, "measurements")?.extract()?;
    let lines = lines
        .into_iter()
        .map(|[width, height, descent]| LineMeasurement {
            width,
            height,
            descent,
        })
        .collect::<Vec<_>>();
    let font: Option<[f64; 3]> = required(d, "font_height")?.extract()?;
    let [ascent, descent, gap] = if let Some(font) = font {
        font
    } else {
        let [height, descent]: [f64; 2] = required(d, "font_fallback")?.extract()?;
        [height - descent, descent, 0.]
    };
    let product = compose_lines(
        &lines,
        FontHeight {
            ascent,
            descent,
            gap,
        },
        crate::text_layout_options::decode(d)?,
    )
    .map_err(value)?;
    let lines = product
        .lines
        .into_iter()
        .map(|line| {
            (
                line.width,
                line.ascent,
                line.descent,
                line.origin[0],
                line.origin[1],
            )
        })
        .collect();
    Ok((
        product.bounds,
        lines,
        product.box_corner,
        product.unrotated_size,
    ))
}
