//! Shared declarative alignment/spacing parser for measured and shaped layouts.
use crate::protocol::{required, value};
use matplotlib_gx_core::text::line_layout::{
    HorizontalAlignment as H, LineLayoutOptions, LineSpacing, RotationMode as R,
    VerticalAlignment as V,
};
use pyo3::{prelude::*, types::PyDict};

fn horizontal(name: &str) -> PyResult<H> {
    match name {
        "left" => Ok(H::Left),
        "center" => Ok(H::Center),
        "right" => Ok(H::Right),
        _ => Err(value("unknown horizontal alignment")),
    }
}
pub(crate) fn decode(d: &Bound<'_, PyDict>) -> PyResult<LineLayoutOptions> {
    let vertical = match required(d, "va")?.extract::<String>()?.as_str() {
        "top" => V::Top,
        "bottom" => V::Bottom,
        "center" => V::Center,
        "baseline" => V::Baseline,
        "center_baseline" => V::CenterBaseline,
        _ => return Err(value("unknown vertical alignment")),
    };
    let mode = match required(d, "mode")?.extract::<String>()?.as_str() {
        "default" => R::Default,
        "anchor" => R::Anchor,
        "xtick" => R::XTick,
        "ytick" => R::YTick,
        _ => return Err(value("unknown rotation mode")),
    };
    let spacing: Option<f64> = required(d, "spacing")?.extract()?;
    Ok(LineLayoutOptions {
        angle: required(d, "angle")?.extract()?,
        horizontal: horizontal(&required(d, "ha")?.extract::<String>()?)?,
        vertical,
        multiline: horizontal(&required(d, "malign")?.extract::<String>()?)?,
        rotation_mode: mode,
        spacing: spacing.map_or(LineSpacing::Normal, LineSpacing::Multiple),
    })
}
