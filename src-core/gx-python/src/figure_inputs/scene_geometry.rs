//! Copy declared NumPy geometry once into device-independent Figure ownership.
use crate::protocol::{required, value};
use matplotlib_gx_core::model::figure::scene_geometry::{
    SceneGeometryUpdate, SceneLineCap, SceneLineJoin, SceneLineStyle, ScenePrimitive,
    ScenePrimitiveUpdate,
};
use numpy::{PyReadonlyArray1, PyReadonlyArray2};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use std::sync::Arc;

fn xyz(value_: &Bound<'_, PyAny>) -> PyResult<Option<Arc<[[f64; 3]]>>> {
    if value_.is_none() {
        return Ok(None);
    }
    let array: PyReadonlyArray2<'_, f64> = value_.extract()?;
    let view = array.as_array();
    if view.ncols() != 3 {
        return Err(value("expected XYZ shape (N,3)"));
    }
    let mut owned = Vec::new();
    owned.try_reserve_exact(view.nrows()).map_err(value)?;
    owned.extend(view.rows().into_iter().map(|r| [r[0], r[1], r[2]]));
    Ok(Some(Arc::from(owned)))
}

pub(super) fn receive(
    d: &Bound<'_, PyDict>,
    budget: usize,
) -> PyResult<(SceneGeometryUpdate, usize)> {
    let active = required(d, "active")?;
    let updates = required(d, "changes")?.cast_into::<PyList>()?;
    let count = active
        .len()?
        .checked_add(updates.len())
        .ok_or_else(|| value("scene metadata count overflow"))?;
    if count > budget {
        return Err(value("Figure scene metadata budget exceeded"));
    }
    let active = active.extract()?;
    let mut changes = Vec::new();
    changes.try_reserve_exact(updates.len()).map_err(value)?;
    for entry in updates.iter() {
        let d = entry.cast_into::<PyDict>()?;
        let id = required(&d, "id")?.extract()?;
        let kind: String = required(&d, "kind")?.extract()?;
        let points = xyz(&required(&d, "xyz")?)?;
        let color: [f32; 4] = required(&d, "color")?.extract()?;
        if color[3] != 1.
            || !color
                .into_iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(&v))
        {
            return Err(value("scene requires opaque finite RGBA"));
        }
        let update = match kind.as_str() {
            "line" => {
                let style = SceneLineStyle {
                    width: required(&d, "width")?.extract()?,
                    color,
                    cap: match required(&d, "cap")?.extract::<String>()?.as_str() {
                        "butt" => SceneLineCap::Butt,
                        "round" => SceneLineCap::Round,
                        "projecting" => SceneLineCap::Square,
                        _ => return Err(value("unsupported cap")),
                    },
                    join: match required(&d, "join")?.extract::<String>()?.as_str() {
                        "miter" => SceneLineJoin::Miter,
                        "round" => SceneLineJoin::Round,
                        "bevel" => SceneLineJoin::Bevel,
                        _ => return Err(value("unsupported join")),
                    },
                };
                match points {
                    Some(xyz) => {
                        ScenePrimitiveUpdate::Replace(Arc::new(ScenePrimitive::Line { xyz, style }))
                    }
                    None => ScenePrimitiveUpdate::LineStyle(style),
                }
            }
            "scatter" => ScenePrimitiveUpdate::Replace(Arc::new(ScenePrimitive::Scatter {
                xyz: points.ok_or_else(|| value("missing scatter geometry"))?,
                color,
                diameter: required(&d, "diameter")?.extract()?,
            })),
            "mesh" => {
                let indices_value = required(&d, "indices")?;
                let indices: PyReadonlyArray1<'_, u32> = indices_value.extract()?;
                let mut owned = Vec::new();
                owned
                    .try_reserve_exact(indices.as_array().len())
                    .map_err(value)?;
                owned.extend(indices.as_array().iter().copied());
                ScenePrimitiveUpdate::Replace(Arc::new(ScenePrimitive::Mesh {
                    xyz: points.ok_or_else(|| value("missing mesh geometry"))?,
                    indices: Arc::from(owned),
                    color,
                }))
            }
            _ => return Err(value("unsupported scene primitive")),
        };
        changes.push((id, update));
    }
    Ok((SceneGeometryUpdate { active, changes }, count))
}
