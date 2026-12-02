//! Owned NumPy → scene descriptors. Python never enters the native render core.
use crate::rendering::FigureRenderer;
use matplotlib_gx_core::{
    render::{
        Mesh3dVertex, Scatter3dPoint,
        backends::scene3d::Scene3dChange,
        primitives::stroke::{LineAppearance, LineCap, LineJoin, projected3d::Stroke3dStyle},
    },
    solve::camera3d::{Camera3dRequest, Projection3d},
};
use numpy::{PyReadonlyArray1, PyReadonlyArray2};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyList},
};
fn err(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
fn get<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)?
        .ok_or_else(|| err(format!("missing {key}")))
}
fn xyz(d: &Bound<'_, PyDict>) -> PyResult<Vec<[f64; 3]>> {
    let value = get(d, "xyz")?;
    let array: PyReadonlyArray2<'_, f64> = value.extract()?;
    let view = array.as_array();
    if view.ncols() != 3 {
        return Err(err("expected XYZ shape (N,3)"));
    }
    Ok(view
        .rows()
        .into_iter()
        .map(|r| [r[0], r[1], r[2]])
        .collect())
}
fn camera(d: &Bound<'_, PyDict>) -> PyResult<Camera3dRequest> {
    let projection: String = get(d, "projection")?.extract()?;
    let (box_aspect, zoom) = if let Some(aspect) = d.get_item("normalized_box_aspect")? {
        if d.contains("zoom")? || d.contains("box_aspect")? {
            return Err(err("ambiguous camera aspect declaration"));
        }
        let aspect: [f64; 3] = aspect.extract()?;
        let zoom = matplotlib_gx_core::solve::camera3d::zoom_from_box_aspect(aspect)
            .map_err(|e| err(format!("camera aspect: {e:?}")))?;
        (aspect, zoom)
    } else {
        (get(d, "box_aspect")?.extract()?, get(d, "zoom")?.extract()?)
    };

    Ok(Camera3dRequest {
        limits: get(d, "limits")?.extract()?,
        box_aspect,
        zoom,
        elev_deg: get(d, "elev")?.extract()?,
        azim_deg: get(d, "azim")?.extract()?,
        roll_deg: 0.,
        distance: get(d, "distance")?.extract()?,
        projection: match projection.as_str() {
            "ortho" => Projection3d::Orthographic,
            "persp" => Projection3d::Perspective { focal_length: 1. },
            _ => return Err(err("unsupported projection")),
        },
    })
}

pub(crate) struct ParsedScene {
    pub id: matplotlib_gx_core::render::chart::composition::ViewId,
    pub camera: Camera3dRequest,
    pub bounds: [[f64; 2]; 2],
    pub clip: [u32; 4],
    pub changes: Vec<Scene3dChange>,
    pub active: Vec<u64>,
    pub labels: Vec<matplotlib_gx_core::render::primitives::text::resident::OverlayLabel>,
    pub query: crate::scene3d_decorations::CameraQuery3d,
}
pub(crate) fn parse(
    entry: &Bound<'_, PyDict>,
    target: [u32; 2],
    dpi: f64,
    first_label: u32,
    service: &mut matplotlib_gx_core::text::TextService,
) -> PyResult<ParsedScene> {
    let id = crate::composition::view_id(&get(entry, "view_id")?)?;
    let description = get(entry, "scene")?.cast_into::<PyDict>()?;
    let request = camera(&get(&description, "camera")?.cast_into::<PyDict>()?)?;
    let decoration = crate::scene3d_decorations::solve(
        &description,
        request,
        target,
        dpi,
        first_label,
        service,
    )?;
    let bounds = decoration.bounds;
    let clip = decoration.clip;
    let mut active: Vec<u64> = get(&description, "active")?.extract()?;
    if decoration.axes_enabled {
        active.insert(0, 0);
    }

    let mut changes = Vec::new();
    for entry in get(&description, "changes")?.cast_into::<PyList>()?.iter() {
        let d = entry.cast_into::<PyDict>()?;
        let id = get(&d, "id")?.extract()?;
        let kind: String = get(&d, "kind")?.extract()?;
        let points = if get(&d, "xyz")?.is_none() {
            None
        } else {
            Some(xyz(&d)?)
        };
        let color: [f32; 4] = get(&d, "color")?.extract()?;
        if color[3] != 1.
            || !color
                .into_iter()
                .all(|v| v.is_finite() && (0.0..=1.0).contains(&v))
        {
            return Err(err("scene requires opaque finite RGBA"));
        }
        changes.push(match kind.as_str() {
            "line" => Scene3dChange::Line {
                id,
                points,
                style: Stroke3dStyle {
                    width_px: get(&d, "width")?.extract()?,
                    rgb_srgb: [color[0], color[1], color[2]],
                    appearance: LineAppearance {
                        cap: match get(&d, "cap")?.extract::<String>()?.as_str() {
                            "butt" => LineCap::Butt,
                            "round" => LineCap::Round,
                            "projecting" => LineCap::Square,
                            _ => return Err(err("unsupported cap")),
                        },
                        join: match get(&d, "join")?.extract::<String>()?.as_str() {
                            "miter" => LineJoin::Miter,
                            "round" => LineJoin::Round,
                            "bevel" => LineJoin::Bevel,
                            _ => return Err(err("unsupported join")),
                        },
                        ..Default::default()
                    },
                    projected_bounds: [[-0.125, 0.125]; 2],
                },
            },
            "scatter" => Scene3dChange::Scatter {
                id,
                points: points
                    .ok_or_else(|| err("missing scatter geometry"))?
                    .into_iter()
                    .map(|xyz| Scatter3dPoint { xyz, rgba: color })
                    .collect(),
                diameter: get(&d, "diameter")?.extract()?,
            },
            "mesh" => {
                let indices_value = get(&d, "indices")?;
                let indices: PyReadonlyArray1<'_, u32> = indices_value.extract()?;
                Scene3dChange::Mesh {
                    id,
                    vertices: points
                        .ok_or_else(|| err("missing mesh geometry"))?
                        .into_iter()
                        .map(|xyz| Mesh3dVertex {
                            xyz,
                            rgb: [color[0], color[1], color[2]],
                        })
                        .collect(),
                    indices: indices.as_array().iter().copied().collect(),
                }
            }
            _ => return Err(err("unsupported scene primitive")),
        });
    }
    if let Some(triad) = decoration.triad {
        changes.insert(0, triad);
    }
    Ok(ParsedScene {
        id,
        camera: request,
        bounds,
        clip,
        changes,
        active,
        labels: decoration.labels,
        query: decoration.query,
    })
}
impl FigureRenderer {
    pub(super) fn draw_scene3d_impl<'py>(
        &mut self,
        py: Python<'py>,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        let items = PyList::empty(py);
        let scene = PyDict::new(py);
        scene.set_item("kind", "scene3d")?;
        scene.set_item("scene", description)?;
        items.append(scene)?;
        for entry in get(description, "labels")?.cast_into::<PyList>()?.iter() {
            let label = entry.cast_into::<PyDict>()?.copy()?;
            label.set_item("kind", "text")?;
            label.set_item("ha", "left")?;
            label.set_item("va", "baseline")?;
            label.set_item("angle", 0)?;
            items.append(label)?;
        }
        let wrapped = self.composition.wrap_legacy(
            py,
            &items,
            matplotlib_gx_core::render::chart::composition::ViewKind::Scene3d,
            [self.width, self.height],
            self.background,
            self.dpi,
        )?;
        self.draw_frame_impl(py, None, &wrapped)
    }
}
