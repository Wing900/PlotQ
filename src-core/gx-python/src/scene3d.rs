//! Owned NumPy → scene descriptors. Python never enters the native render core.
use crate::rendering::FigureRenderer;
use matplotlib_gx_core::{
    render::{
        Mesh3dVertex, Scatter3dPoint,
        backends::scene3d::{Scene3d, Scene3dChange, Scene3dFrame},
        primitives::{
            stroke::{LineAppearance, LineCap, LineJoin, projected3d::Stroke3dStyle},
            text::{TextLabelId, resident::OverlayLabel},
        },
    },
    solve::camera3d::{Camera3dRequest, Projection3d},
    text::{TextStyle, TextWrap},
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
    Ok(Camera3dRequest {
        limits: get(d, "limits")?.extract()?,
        box_aspect: get(d, "box_aspect")?.extract()?,
        zoom: get(d, "zoom")?.extract()?,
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

impl FigureRenderer {
    pub(super) fn draw_scene3d_impl<'py>(
        &mut self,
        py: Python<'py>,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        let request = camera(&get(description, "camera")?.cast_into::<PyDict>()?)?;
        let bounds = get(description, "bounds")?.extract()?;
        let clip = get(description, "clip")?.extract()?;
        let active: Vec<u64> = get(description, "active")?.extract()?;
        let mut changes = Vec::new();
        for entry in get(description, "changes")?.cast_into::<PyList>()?.iter() {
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
        let mut labels = Vec::new();
        let service = self
            .service
            .as_mut()
            .ok_or_else(|| err("target not configured"))?;
        for (index, entry) in get(description, "labels")?
            .cast_into::<PyList>()?
            .iter()
            .enumerate()
        {
            let d = entry.cast_into::<PyDict>()?;
            let text: String = get(&d, "text")?.extract()?;
            let size: f64 = get(&d, "size")?.extract()?;
            let position: [f64; 2] = get(&d, "position")?.extract()?;
            let color: [f32; 4] = get(&d, "color")?.extract()?;
            let measured = service
                .measure(
                    &text,
                    TextStyle {
                        font_size_pt: size,
                        dpi: self.dpi,
                        weight: 400,
                        italic: false,
                        wrap: TextWrap::None,
                    },
                )
                .map_err(err)?;
            labels.push(OverlayLabel {
                id: TextLabelId::new(index as u32, 0),
                shaped: measured.shaped,
                pen_x: position[0],
                baseline_y: position[1],
                color: color.map(|v| (v * 255.).round() as u8),
                clip: None,
                painter_rank: 0,
                turn: 0,
            });
        }
        let renderer = self
            .renderer
            .as_mut()
            .ok_or_else(|| err("target not configured"))?;
        self.text_resources.prepare(renderer, &labels)?;
        if self.scene3d.is_none() {
            self.scene3d = Some(Scene3d::new(renderer).map_err(err)?);
        }
        #[cfg(feature = "window")]
        let surface = self.surface.as_mut();
        #[cfg(not(feature = "window"))]
        let surface = None;
        let receipt = renderer.draw_managed_scene3d(
            self.scene3d
                .as_mut()
                .ok_or_else(|| err("scene initialization failed"))?,
            Scene3dFrame {
                camera: request,
                bounds,
                clip,
                changes,
                active: &active,
                labels: &labels,
            },
            service,
            surface,
        );
        let receipt = match receipt {
            Ok(receipt) => receipt,
            Err(matplotlib_gx_core::render::RenderError::FrameBusy) => None,
            Err(error) => return Err(err(error)),
        };
        let result = PyDict::new(py);
        result.set_item("submitted", receipt.is_some())?;
        result.set_item("submissions", u32::from(receipt.is_some()))?;
        if let Some(r) = receipt {
            self.valid = true;
            self.frame_count += 1;
            result.set_item("frame_count", self.frame_count)?;
            result.set_item("geometry_upload_bytes", r.geometry_upload_bytes)?;
            result.set_item("index_upload_bytes", r.index_upload_bytes)?;
            result.set_item("camera_upload_bytes", r.camera_upload_bytes)?;
            result.set_item("scene_object_count", r.object_count)?;
        }
        Ok(result)
    }
}
