//! Explicit offscreen rendering ABI. No Python references survive a call.
use crate::bindings::LineSession;
use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::render::{
    chart::figure::{FigureFrame, FigureItem, FigurePrimitive, FigureRect},
    primitives::text::{TextLabelId, resident::OverlayLabel},
};
use matplotlib_gx_core::{
    model::LineId,
    render::{
        Antialiasing, LineAppearance, LineRenderRequest, LineView, OffscreenRenderer,
        RendererConfig,
    },
    text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap},
};
use numpy::{IntoPyArray, PyArray3};
use pyo3::{
    exceptions::{PyRuntimeError, PyValueError},
    prelude::*,
    types::{PyDict, PyList},
};
use std::sync::Arc;
fn runtime(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(e.to_string())
}
fn value(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
fn required<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)?
        .ok_or_else(|| value(format!("missing {key}")))
}
fn clip(d: &Bound<'_, PyDict>) -> PyResult<Option<ClipRect>> {
    let c = d.get_item("clip")?;
    match c {
        Some(c) if !c.is_none() => {
            let b: [f64; 4] = c.extract()?;
            Ok(Some(
                ClipRect::from_display_pixels(b[0], b[1], b[2], b[3]).map_err(value)?,
            ))
        }
        _ => Ok(None),
    }
}
fn rgba(d: &Bound<'_, PyDict>) -> PyResult<[f32; 4]> {
    let c: [f32; 4] = required(d, "color")?.extract()?;
    if c.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
        return Err(value("invalid RGBA"));
    }
    Ok(c)
}
fn style(size: f64, dpi: f64) -> TextStyle {
    TextStyle {
        font_size_pt: size,
        dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

#[pyclass(unsendable, module = "matplotlib_gx._native")]
pub(crate) struct FigureRenderer {
    pub(super) scene3d: Option<matplotlib_gx_core::render::backends::scene3d::Scene3d>,
    owner: Arc<()>,
    #[cfg(feature = "render")]
    collection_owner: Option<Arc<()>>,
    image_owner: Option<Arc<()>>,
    fill_owner: Option<Arc<()>>,
    pub(super) renderer: Option<OffscreenRenderer>,
    #[cfg(feature = "window")]
    pub(super) surface: Option<matplotlib_gx_core::render::backends::FigureSurface>,
    #[cfg(feature = "window")]
    window: Option<Arc<winit::window::Window>>,
    pub(super) service: Option<TextService>,
    closed: bool,
    pub(super) valid: bool,
    width: u32,
    height: u32,
    pub(super) dpi: f64,
    background: [u8; 4],
    font: Option<(String, String)>,
    pub(super) frame_count: u64,
    readback_count: u64,
    pub(super) text_resources: crate::render_text::TextResources,
    decorations: crate::render_decorations::Decorations,
    user_ids: Vec<LineId>,
}
#[pymethods]
impl FigureRenderer {
    fn draw_scene3d<'py>(
        &mut self,
        py: Python<'py>,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.draw_scene3d_impl(py, description)
    }
    #[new]
    fn new(lines: &LineSession) -> PyResult<Self> {
        if lines.store.stats().closed {
            return Err(runtime("line session closed"));
        }
        Ok(Self {
            scene3d: None,
            owner: lines.owner.clone(),
            #[cfg(feature = "render")]
            collection_owner: None,
            image_owner: None,
            fill_owner: None,
            renderer: None,
            #[cfg(feature = "window")]
            surface: None,
            #[cfg(feature = "window")]
            window: None,
            service: None,
            closed: false,
            valid: false,
            width: 0,
            height: 0,
            dpi: 100.,
            background: [255; 4],
            font: None,
            frame_count: 0,
            readback_count: 0,
            text_resources: Default::default(),
            decorations: Default::default(),
            user_ids: Vec::new(),
        })
    }
    #[cfg(feature = "render")]
    fn bind_collections(
        &mut self,
        collections: &crate::collections::CollectionSession,
    ) -> PyResult<()> {
        self.ensure_open()?;
        collections.require_open()?;
        if self
            .collection_owner
            .as_ref()
            .is_some_and(|owner| !Arc::ptr_eq(owner, &collections.owner))
        {
            return Err(runtime("foreign collection session"));
        }
        self.collection_owner = Some(collections.owner.clone());
        Ok(())
    }

    fn bind_images(&mut self, images: &crate::images::ImageSession) -> PyResult<()> {
        self.ensure_open()?;
        images.require_open()?;
        if self
            .image_owner
            .as_ref()
            .is_some_and(|owner| !Arc::ptr_eq(owner, &images.owner))
        {
            return Err(runtime("foreign image session"));
        }
        self.image_owner = Some(images.owner.clone());
        Ok(())
    }

    fn bind_fills(&mut self, fills: &crate::fills::FillSession) -> PyResult<()> {
        self.ensure_open()?;
        fills.require_open()?;
        if self
            .fill_owner
            .as_ref()
            .is_some_and(|owner| !Arc::ptr_eq(owner, &fills.owner))
        {
            return Err(runtime("foreign fill session"));
        }
        self.fill_owner = Some(fills.owner.clone());
        Ok(())
    }
    fn configure_target(
        &mut self,
        width_px: u32,
        height_px: u32,
        dpi: f64,
        background: [u8; 4],
        font_file: String,
        font_sha256: String,
    ) -> PyResult<()> {
        self.ensure_open()?;
        if width_px == 0 || height_px == 0 || !dpi.is_finite() || dpi <= 0. {
            return Err(value("invalid target size or DPI"));
        }
        let key = (font_file.clone(), font_sha256.clone());
        if self.font.as_ref() != Some(&key) {
            let manifest = FontManifest::new()
                .with_face(FontFaceRecord {
                    role: FontRole::Primary,
                    family: "DejaVu Sans".into(),
                    path: font_file.into(),
                    sha256: font_sha256,
                    face_index: 0,
                    weight: 400,
                    license: "caller-provided licensed font".into(),
                    covers_han: false,
                })
                .map_err(value)?;
            let service = TextService::new(&manifest, TextLimits::default()).map_err(value)?;
            self.service = Some(service);
            self.font = Some(key);
            // Font revision keys are local to TextService; do not retain an
            // atlas created by a previous service after reconfiguration.
            self.text_resources = Default::default();
        }
        let resized = [self.width, self.height] != [width_px, height_px];
        if self.renderer.is_none() {
            let renderer = OffscreenRenderer::new(RendererConfig {
                width: width_px,
                height: height_px,
                antialiasing: Antialiasing::Msaa4,
                background_srgb8: background,
                ..RendererConfig::default()
            })
            .map_err(runtime)?;
            #[cfg(feature = "window")]
            if let Some(window) = self.window.as_ref() {
                self.surface = Some(
                    renderer
                        .create_figure_surface(window.clone())
                        .map_err(runtime)?,
                );
            }
            self.renderer = Some(renderer);
            self.text_resources = Default::default();
            self.valid = false;
            self.decorations.clear();
            self.user_ids.clear();
        } else if resized {
            self.renderer
                .as_mut()
                .ok_or_else(|| runtime("missing renderer"))?
                .resize_target(width_px, height_px)
                .map_err(runtime)?;
            self.text_resources = Default::default();
            self.valid = false;
        }
        if background != self.background {
            self.renderer
                .as_mut()
                .ok_or_else(|| runtime("missing renderer"))?
                .set_background(background);
            self.valid = false;
        }
        self.width = width_px;
        self.height = height_px;
        self.dpi = dpi;
        self.background = background;
        Ok(())
    }
    fn measure_text(&mut self, text: &str, size_points: f64) -> PyResult<(f64, f64, f64)> {
        self.ensure_open()?;
        let m = &self
            .service
            .as_mut()
            .ok_or_else(|| runtime("target not configured"))?
            .measure(text, style(size_points, self.dpi))
            .map_err(value)?
            .shaped
            .metrics;
        let (height, descent) = m
            .ink
            .map(|i| (i.height(), (-i.min_y).max(0.)))
            .unwrap_or((0., 0.));
        Ok((m.advance_px, height, descent))
    }
    fn draw_frame<'py>(
        &mut self,
        py: Python<'py>,
        lines: &LineSession,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        if !Arc::ptr_eq(&self.owner, &lines.owner) || lines.store.stats().closed {
            return Err(runtime("foreign or closed line session"));
        }
        #[cfg(feature = "render")]
        let collection_object = description.get_item("collections")?;
        #[cfg(feature = "render")]
        let collection_authority = collection_object
            .as_ref()
            .map(|s| s.extract::<PyRef<'_, crate::collections::CollectionSession>>())
            .transpose()?;
        #[cfg(feature = "render")]
        if let Some(collections) = collection_authority.as_ref() {
            collections.require_open()?;
            if !self
                .collection_owner
                .as_ref()
                .is_some_and(|owner| Arc::ptr_eq(owner, &collections.owner))
            {
                return Err(runtime("foreign or unbound collection session"));
            }
        }
        #[cfg(feature = "render")]
        let mut marker_requests = Vec::new();
        let image_object = description.get_item("images")?;
        let image_authority = image_object
            .as_ref()
            .map(|s| s.extract::<PyRef<'_, crate::images::ImageSession>>())
            .transpose()?;
        if let Some(images) = image_authority.as_ref() {
            images.require_open()?;
            if !self
                .image_owner
                .as_ref()
                .is_some_and(|owner| Arc::ptr_eq(owner, &images.owner))
            {
                return Err(runtime("foreign or unbound image session"));
            }
        }
        let fill_object = description.get_item("fills")?;
        let fill_authority = fill_object
            .as_ref()
            .map(|s| s.extract::<PyRef<'_, crate::fills::FillSession>>())
            .transpose()?;
        if let Some(fills) = fill_authority.as_ref() {
            fills.require_open()?;
            if !self
                .fill_owner
                .as_ref()
                .is_some_and(|owner| Arc::ptr_eq(owner, &fills.owner))
            {
                return Err(runtime("foreign or unbound fill session"));
            }
        }
        let mut fill_requests = Vec::new();
        let mut used_fills = std::collections::HashSet::new();
        let mut image_requests = Vec::new();
        let entries = required(description, "items")?.cast_into::<PyList>()?;
        let mut user_specs = Vec::new();
        let mut decorations = Vec::new();
        let mut items = Vec::new();
        let mut labels = Vec::new();
        // All Python parsing and semantic validation precede GPU frame encoding.
        let mut sources = Vec::new();
        for entry in entries.iter() {
            let d = entry.cast_into::<PyDict>()?;
            let kind: String = required(&d, "kind")?.extract()?;
            let clipping = clip(&d)?;
            match kind.as_str() {
                "rect" => {
                    let bounds: [f64; 4] = required(&d, "bounds")?.extract()?;
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Rect(FigureRect {
                            bounds,
                            color: rgba(&d)?,
                        }),
                        clip: clipping,
                    });
                }
                "line" => {
                    let id: u64 = required(&d, "id")?.extract()?;
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let line = lines.store.get(id).map_err(runtime)?;
                    let view = LineView::from_ranges(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                        self.dpi,
                    )
                    .map_err(value)?;
                    let index = u32::try_from(sources.len()).map_err(value)?;
                    sources.push((true, user_specs.len()));
                    let cap: String = required(&d, "cap")?.extract()?;
                    let join: String = required(&d, "join")?.extract()?;
                    use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineJoin};
                    let appearance = LineAppearance {
                        cap: match cap.as_str() {
                            "butt" => LineCap::Butt,
                            "round" => LineCap::Round,
                            "projecting" => LineCap::Square,
                            _ => return Err(value("unsupported cap")),
                        },
                        join: match join.as_str() {
                            "miter" => LineJoin::Miter,
                            "round" => LineJoin::Round,
                            "bevel" => LineJoin::Bevel,
                            _ => return Err(value("unsupported join")),
                        },
                        miter_limit: 4.0,
                    };
                    let dash = d
                        .get_item("dash")?
                        .map(|payload| -> PyResult<_> {
                            let (offset, pattern): (f64, Vec<f64>) = payload.extract()?;
                            matplotlib_gx_core::render::primitives::stroke::LineDash::new(
                                &pattern,
                                offset,
                                appearance.cap,
                                appearance.join,
                                appearance.miter_limit,
                            )
                            .map(|dash| dash.with_device_limits())
                            .map_err(value)
                        })
                        .transpose()?;
                    user_specs.push((line, view, appearance, dash));
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Stroke(index),
                        clip: clipping,
                    });
                }
                "stroke" => {
                    let xy: Vec<[f64; 2]> = required(&d, "xy")?.extract()?;
                    let color = rgba(&d)?;
                    let width: f64 = required(&d, "width")?.extract()?;
                    let index = u32::try_from(sources.len()).map_err(value)?;
                    sources.push((false, decorations.len()));
                    decorations.push((xy, color, width));
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Stroke(index),
                        clip: clipping,
                    });
                }
                #[cfg(feature = "render")]
                "marker" => {
                    use matplotlib_gx_core::{
                        render::chart::figure::FigureMarker, solve::LinearTransform,
                    };
                    let collections = collection_authority
                        .as_ref()
                        .ok_or_else(|| value("missing collection authority"))?;
                    let id: u64 = required(&d, "id")?.extract()?;
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let transform = LinearTransform::new(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                    )
                    .map_err(value)?;
                    let index = u32::try_from(marker_requests.len()).map_err(value)?;
                    marker_requests.push(FigureMarker {
                        handle: collections.handle(id)?,
                        transform,
                    });
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Marker(index),
                        clip: clipping,
                    });
                }
                "fill" => {
                    use matplotlib_gx_core::{
                        render::chart::figure::FigureFill, solve::LinearTransform,
                    };
                    let fills = fill_authority
                        .as_ref()
                        .ok_or_else(|| value("missing fill authority"))?;
                    let id: u64 = required(&d, "id")?.extract()?;
                    if !used_fills.insert(id) {
                        return Err(value("duplicate fill collection"));
                    }
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let transform = LinearTransform::new(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                    )
                    .map_err(value)?;
                    for &handle in fills.handles(id)? {
                        let index = u32::try_from(fill_requests.len()).map_err(value)?;
                        fill_requests.push(FigureFill { handle, transform });
                        items.push(FigureItem {
                            primitive: FigurePrimitive::Fill(index),
                            clip: clipping,
                        });
                    }
                }
                "image" => {
                    use matplotlib_gx_core::{
                        render::{chart::figure::FigureImage, primitives::image::ImageDraw},
                        solve::LinearTransform,
                    };
                    let images = image_authority
                        .as_ref()
                        .ok_or_else(|| value("missing image authority"))?;
                    let id: u64 = required(&d, "id")?.extract()?;
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let extent: [f64; 4] = required(&d, "extent")?.extract()?;
                    let alpha: f32 = required(&d, "alpha")?.extract()?;
                    let transform = LinearTransform::new(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                    )
                    .map_err(value)?;
                    let index = u32::try_from(image_requests.len()).map_err(value)?;
                    image_requests.push(FigureImage {
                        handle: images.handle(id)?,
                        draw: ImageDraw {
                            extent,
                            alpha,
                            clip: None,
                        },
                        transform,
                    });
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Image(index),
                        clip: clipping,
                    });
                }
                "text" => {
                    let text: String = required(&d, "text")?.extract()?;
                    let size: f64 = required(&d, "size")?.extract()?;
                    let anchor: [f64; 2] = required(&d, "position")?.extract()?;
                    let color = rgba(&d)?;
                    let ha: String = required(&d, "ha")?.extract()?;
                    let va: String = required(&d, "va")?.extract()?;
                    let angle: f64 = required(&d, "angle")?.extract()?;
                    if ![0., 90., 180., 270.].contains(&angle.rem_euclid(360.))
                        || !anchor.iter().all(|v| v.is_finite())
                    {
                        return Err(value("only quarter-turn finite text is supported"));
                    }
                    let measured = self
                        .service
                        .as_mut()
                        .ok_or_else(|| runtime("target not configured"))?
                        .measure(&text, style(size, self.dpi))
                        .map_err(value)?;
                    let m = &measured.shaped.metrics;
                    let ink = m.ink_or_empty();
                    let dx = match ha.as_str() {
                        "left" => 0.,
                        "center" => -m.advance_px / 2.,
                        "right" => -m.advance_px,
                        _ => return Err(value("unsupported horizontal alignment")),
                    };
                    let dy = match va.as_str() {
                        "baseline" => 0.,
                        "bottom" => -ink.min_y,
                        "top" => -ink.max_y,
                        "center" => -(ink.min_y + ink.max_y) / 2.,
                        "center_baseline" => -(m.ascent_px - m.descent_px) / 2.,
                        _ => return Err(value("unsupported vertical alignment")),
                    };
                    let turn = (angle.rem_euclid(360.) / 90.) as u8;
                    let (dx, dy) = match turn {
                        0 => (dx, dy),
                        1 => (-dy, dx),
                        2 => (-dx, -dy),
                        _ => (dy, -dx),
                    };
                    // Resident rotation consumes cosmic line-top glyph Y,
                    // while the public descriptor anchor is baseline-relative.
                    // place_rotated turns that ascent into -X/+X/-Y for turns
                    // 1/3/2 respectively; undo only that coordinate convention.
                    let (origin_x, origin_y) = match turn {
                        1 => (m.ascent_px, 0.),
                        2 => (0., m.ascent_px),
                        3 => (-m.ascent_px, 0.),
                        _ => (0., 0.),
                    };
                    let id = TextLabelId::new(u32::try_from(labels.len()).map_err(value)?, 0);
                    labels.push(OverlayLabel {
                        id,
                        shaped: measured.shaped,
                        pen_x: anchor[0] + dx + origin_x,
                        baseline_y: anchor[1] + dy + origin_y,
                        color: color.map(|v| (v * 255.).round() as u8),
                        clip: None,
                        painter_rank: 0,
                        turn,
                    });
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Text(id),
                        clip: clipping,
                    });
                }
                _ => return Err(value(format!("unsupported descriptor {kind}"))),
            }
        }
        let user_ids: Vec<_> = user_specs.iter().map(|(line, _, _, _)| line.id()).collect();
        self.decorations.sync(decorations, &user_ids)?;
        let retired_decorations = self.decorations.take_retired();
        let decoration_models = self.decorations.lines();
        let display = LineView::from_ranges(
            [0., f64::from(self.width)],
            [0., f64::from(self.height)],
            [f64::from(self.width), f64::from(self.height)],
            self.dpi,
        )
        .map_err(value)?;
        let requests: Vec<_> = sources
            .iter()
            .map(|(user, index)| {
                let (line, view, appearance, dash) = if *user {
                    user_specs[*index]
                } else {
                    (
                        &decoration_models[*index],
                        display,
                        LineAppearance::default(),
                        None,
                    )
                };
                LineRenderRequest {
                    line,
                    view,
                    appearance,
                    dash,
                }
            })
            .collect();
        let renderer = self
            .renderer
            .as_mut()
            .ok_or_else(|| runtime("target not configured"))?;
        for id in retired_decorations {
            renderer.remove_line(id);
        }
        for id in &self.user_ids {
            if !user_ids.contains(id) {
                renderer.remove_line(*id);
            }
        }
        self.text_resources.prepare(renderer, &labels)?;
        // Retained models keep revisions even when a later native prepare fails.
        self.user_ids = user_ids;
        let frame = FigureFrame {
            strokes: &requests,
            labels: &labels,
            items: &items,
        };
        let service = self
            .service
            .as_mut()
            .ok_or_else(|| runtime("missing text service"))?;
        let resources = matplotlib_gx_core::render::chart::figure::FigureResources {
            images: image_authority.as_ref().map(|images| {
                matplotlib_gx_core::render::chart::figure::FigureImages {
                    scene: &images.scene,
                    requests: &image_requests,
                }
            }),
            #[cfg(feature = "render")]
            markers: collection_authority.as_ref().map(|collections| {
                matplotlib_gx_core::render::chart::figure::FigureMarkers {
                    scene: &collections.scene,
                    requests: &marker_requests,
                }
            }),
            fills: fill_authority.as_ref().map(|fills| {
                matplotlib_gx_core::render::chart::figure::FigureFills {
                    scene: &fills.scene,
                    requests: &fill_requests,
                }
            }),
            ..Default::default()
        };
        #[cfg(feature = "window")]
        let receipt = if let Some(surface) = self.surface.as_mut() {
            renderer
                .draw_figure_on_surface(surface, frame, service, resources)
                .map_err(runtime)?
        } else {
            Some(
                renderer
                    .draw_figure_with_resources(frame, service, resources)
                    .map_err(runtime)?,
            )
        };
        #[cfg(not(feature = "window"))]
        let receipt = Some(
            renderer
                .draw_figure_with_resources(frame, service, resources)
                .map_err(runtime)?,
        );
        let Some(receipt) = receipt else {
            let result = PyDict::new(py);
            result.set_item("submitted", false)?;
            result.set_item("submissions", 0)?;
            return Ok(result);
        };
        if receipt.resident.is_some_and(|r| !r.published) {
            self.valid = false;
            return Err(runtime(format!(
                "resident text frame did not publish: {:?}",
                receipt.resident
            )));
        }
        self.scene3d = None;
        self.valid = true;
        self.frame_count += 1;
        let result = PyDict::new(py);
        result.set_item("submitted", true)?;
        result.set_item("frame_count", self.frame_count)?;
        result.set_item("submissions", receipt.frame_submissions)?;
        result.set_item("render_passes", receipt.render_passes)?;
        result.set_item("command_buffers", receipt.command_buffers)?;
        result.set_item(
            "stroke_point_bytes",
            receipt.strokes.prepared.point_upload_bytes,
        )?;
        result.set_item(
            "stroke_points_scanned",
            receipt.strokes.prepared.data_point_scans,
        )?;
        #[cfg(feature = "render")]
        if let Some(markers) = receipt.markers {
            result.set_item("marker_point_bytes", markers.point_bytes)?;
            result.set_item("marker_points_scanned", markers.points_scanned)?;
            result.set_item("marker_upload_bytes", markers.upload_bytes())?;
            result.set_item("marker_draw_calls", markers.draws)?;
        }
        if let Some(images) = receipt.images {
            result.set_item("image_matrix_bytes", images.matrix_bytes)?;
            result.set_item("image_lut_bytes", images.lut_bytes)?;
            result.set_item("image_params_bytes", images.params_bytes)?;
            result.set_item("image_upload_bytes", images.upload_bytes())?;
            result.set_item("image_draw_calls", images.draws)?;
        }
        if let Some(fills) = receipt.fills {
            result.set_item("fill_geometry_bytes", fills.geometry_bytes)?;
            result.set_item("fill_parameter_bytes", fills.parameter_bytes)?;
            result.set_item("fill_draw_calls", fills.draws)?;
        }
        Ok(result)
    }
    fn readback_rgba<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyArray3<u8>>> {
        self.ensure_open()?;
        if !self.valid {
            return Err(runtime("no successful frame for current target"));
        }
        let image = self
            .renderer
            .as_mut()
            .ok_or_else(|| runtime("target not configured"))?
            .readback()
            .map_err(runtime)?;
        let array = numpy::ndarray::Array3::from_shape_vec(
            (image.height as usize, image.width as usize, 4),
            image.rgba,
        )
        .map_err(runtime)?;
        self.readback_count += 1;
        Ok(array.into_pyarray(py))
    }
    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("closed", self.closed)?;
        d.set_item("frame_count", self.frame_count)?;
        d.set_item("readback_count", self.readback_count)?;
        d.set_item("has_valid_frame", self.valid)?;
        d.set_item("width", self.width)?;
        d.set_item("height", self.height)?;
        d.set_item(
            "sample_count",
            self.renderer.as_ref().map(|r| r.info().sample_count),
        )?;
        d.set_item(
            "antialiasing",
            self.renderer
                .as_ref()
                .map(|r| r.info().antialiasing.as_str()),
        )?;
        d.set_item(
            "adapter",
            self.renderer.as_ref().map(|r| r.info().adapter.as_str()),
        )?;
        d.set_item(
            "backend",
            self.renderer.as_ref().map(|r| r.info().backend.as_str()),
        )?;
        d.set_item(
            "resident_line_count",
            self.renderer
                .as_ref()
                .map_or(0, |r| r.resident_line_count()),
        )?;
        d.set_item(
            "resident_label_capacity",
            self.text_resources.label_capacity,
        )?;
        d.set_item(
            "resident_instance_capacity",
            self.text_resources.instance_capacity,
        )?;
        Ok(d)
    }
    fn close(&mut self) {
        self.scene3d = None;
        #[cfg(feature = "window")]
        {
            self.surface = None;
            self.window = None;
        }
        self.renderer = None;
        self.service = None;
        self.text_resources = Default::default();
        self.closed = true;
        self.valid = false;
        self.decorations.clear();
        self.user_ids.clear();
    }

    #[cfg(feature = "window")]
    fn attach_window(&mut self, window: &crate::window::NativeWindow) -> PyResult<()> {
        self.ensure_open()?;
        let renderer = self
            .renderer
            .as_ref()
            .ok_or_else(|| runtime("configure target before window attachment"))?;
        let surface = renderer
            .create_figure_surface(window.window.clone())
            .map_err(runtime)?;
        self.surface = Some(surface);
        self.window = Some(window.window.clone());
        Ok(())
    }
}
impl FigureRenderer {
    pub(super) fn ensure_open(&self) -> PyResult<()> {
        if self.closed {
            Err(runtime("figure renderer closed"))
        } else {
            Ok(())
        }
    }
}
