//! Explicit offscreen rendering ABI. No Python references survive a call.
use crate::bindings::LineSession;
use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::{
    model::LineId,
    render::{Antialiasing, OffscreenRenderer, RendererConfig},
    text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap},
};
use numpy::{IntoPyArray, PyArray3};
use pyo3::{exceptions::PyRuntimeError, prelude::*, types::PyDict};
use std::sync::Arc;
pub(super) fn runtime(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(e.to_string())
}
pub(crate) use crate::protocol::{required, value};
pub(super) fn clip(d: &Bound<'_, PyDict>) -> PyResult<Option<ClipRect>> {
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
pub(super) fn rgba(d: &Bound<'_, PyDict>) -> PyResult<[f32; 4]> {
    let c: [f32; 4] = required(d, "color")?.extract()?;
    if c.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
        return Err(value("invalid RGBA"));
    }
    Ok(c)
}
pub(super) fn style(size: f64, dpi: f64) -> TextStyle {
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
    pub(super) composition: crate::composition::CompositionState,
    pub(super) owner: Arc<()>,
    #[cfg(feature = "render")]
    pub(super) collection_owner: Option<Arc<()>>,
    pub(super) image_owner: Option<Arc<()>>,
    pub(super) fill_owner: Option<Arc<()>>,
    pub(super) renderer: Option<OffscreenRenderer>,
    #[cfg(feature = "window")]
    pub(super) surface: Option<matplotlib_gx_core::render::backends::FigureSurface>,
    #[cfg(feature = "window")]
    window: Option<Arc<winit::window::Window>>,
    pub(super) service: Option<TextService>,
    closed: bool,
    pub(super) valid: bool,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) dpi: f64,
    pub(super) background: [u8; 4],
    font: Option<(String, String)>,
    pub(super) frame_count: u64,
    readback_count: u64,
    pub(super) text_resources: crate::render_text::TextResources,
    pub(super) decorations: crate::render_decorations::Decorations,
    pub(super) user_ids: Vec<LineId>,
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
    #[pyo3(signature=(lines, figure=None))]
    fn new(
        lines: &LineSession,
        figure: Option<&crate::figure_session::NativeFigureSession>,
    ) -> PyResult<Self> {
        if lines.store.stats().closed {
            return Err(runtime("line session closed"));
        }
        Ok(Self {
            composition: crate::composition::CompositionState::new(
                figure.map(|figure| figure.state.clone()),
            )?,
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
        }
        if resized {
            self.composition.target_generation = self
                .composition
                .target_generation
                .checked_add(1)
                .ok_or_else(|| value("target generation exhausted"))?;
        }
        self.width = width_px;
        self.height = height_px;
        self.dpi = dpi;
        self.background = background;
        Ok(())
    }
    fn configure_scientific_fonts(
        &mut self,
        fonts: Vec<crate::render_labels::scientific::MetricFont>,
    ) -> PyResult<()> {
        self.ensure_open()?;
        self.configure_scientific_fonts_impl(fonts)
    }
    fn measure_scientific(
        &mut self,
        text: &str,
        size_points: f64,
        family: &str,
        quad_candidates: Vec<(usize, u32)>,
    ) -> PyResult<crate::render_labels::scientific::ScientificOutput> {
        self.ensure_open()?;
        self.measure_scientific_impl(text, size_points, family, quad_candidates)
    }
    fn font_height_metrics(&mut self, size_points: f64) -> PyResult<(f64, f64, f64)> {
        self.ensure_open()?;
        self.font_height_metrics_impl(size_points)
    }
    fn layout_text(
        &mut self,
        description: &Bound<'_, PyDict>,
    ) -> PyResult<crate::render_labels::layout::TextLayoutOutput> {
        self.ensure_open()?;
        self.layout_text_impl(description)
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
        self.draw_frame_impl(py, Some(lines), description)
    }
    fn draw_composition<'py>(
        &mut self,
        py: Python<'py>,
        lines: &LineSession,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.draw_frame_impl(py, Some(lines), description)
    }
    fn transition_views(
        &mut self,
        removed: Vec<(u64, u32, u64)>,
        kinds: Vec<String>,
    ) -> PyResult<Vec<(u64, u32, u64)>> {
        self.ensure_open()?;
        crate::figure_inputs::transition(
            &mut *self
                .composition
                .session
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            removed,
            kinds,
        )
    }
    fn allocate_views(&mut self, kinds: Vec<String>) -> PyResult<Vec<(u64, u32, u64)>> {
        self.ensure_open()?;
        crate::figure_inputs::allocate(
            &mut *self
                .composition
                .session
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            kinds,
        )
    }
    fn release_views(&mut self, ids: Vec<(u64, u32, u64)>) -> PyResult<()> {
        self.ensure_open()?;
        crate::figure_inputs::release(
            &mut *self
                .composition
                .session
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            ids,
        )
    }
    fn create_range_input(
        &mut self,
        expected_revision: u64,
        declaration: &Bound<'_, PyDict>,
    ) -> PyResult<(u64, u32, u64)> {
        self.ensure_open()?;
        crate::figure_inputs::create_range(
            &mut *self
                .composition
                .session
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            expected_revision,
            declaration,
        )
    }
    fn update_range_input(
        &mut self,
        expected_revision: u64,
        id: (u64, u32, u64),
        declaration: &Bound<'_, PyDict>,
    ) -> PyResult<u64> {
        self.ensure_open()?;
        crate::figure_inputs::update_range(
            &mut *self
                .composition
                .session
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            expected_revision,
            id,
            declaration,
        )
    }
    fn update_range_data(
        &mut self,
        expected_revision: u64,
        declarations: &Bound<'_, pyo3::types::PyList>,
    ) -> PyResult<u64> {
        self.ensure_open()?;
        crate::figure_inputs::update_data(
            &mut *self
                .composition
                .session
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            expected_revision,
            declarations,
        )
    }
    fn query_range_input<'py>(
        &self,
        py: Python<'py>,
        id: (u64, u32, u64),
    ) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        crate::figure_inputs::query_range(
            &*self
                .composition
                .session
                .try_borrow()
                .map_err(|_| value("Figure session already mutably borrowed"))?,
            py,
            id,
        )
    }
    fn composition_identity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        let result = PyDict::new(py);
        result.set_item("owner", self.composition.owner)?;
        result.set_item("target_generation", self.composition.target_generation)?;
        result.set_item("accepted_revision", self.composition.revision)?;
        result.set_item("max_views", crate::composition::MAX_VIEWS)?;
        result.set_item("max_slots", crate::composition::MAX_INPUTS)?;
        result.set_item(
            "input_revision",
            self.composition
                .session
                .try_borrow()
                .map_err(|_| value("Figure session already mutably borrowed"))?
                .inputs
                .revision()
                .value(),
        )?;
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
            "scene_pipeline_bundle_count",
            self.renderer
                .as_ref()
                .map_or(0, |r| r.scene3d_pipeline_bundle_count()),
        )?;
        d.set_item("retained_scene_count", self.composition.scenes.len())?;
        d.set_item("retained_user_line_count", self.user_ids.len())?;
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
        self.composition.scenes.clear();
        self.composition.live.clear();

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
        self.composition
            .session
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        if self.closed {
            Err(runtime("figure renderer closed"))
        } else {
            Ok(())
        }
    }
}
