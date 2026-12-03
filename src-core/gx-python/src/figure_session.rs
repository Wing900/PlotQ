//! CPU Figure authority, shared by standard queries and optional render targets.
use crate::protocol::value;
use matplotlib_gx_core::model::figure::{FigureInputs, declarations::Declaration};
use pyo3::{prelude::*, types::PyDict};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(all(test, feature = "text"))]
mod tests {
    use super::*;

    #[test]
    fn borrowed_text_close_preserves_open_figure_and_inputs() {
        let mut session = NativeFigureSession::new().unwrap();
        let text = session.state.borrow().text.clone();
        let held = text.borrow_mut();
        assert!(session.close().is_err());
        assert!(!session.state.borrow().closed);
        assert!(session.allocate_views(vec!["cartesian2d".into()]).is_ok());
        drop(held);
        session.close().unwrap();
        assert!(session.state.borrow().closed);
        assert!(session.allocate_views(vec!["cartesian2d".into()]).is_err());
    }
}
pub(crate) const MAX_VIEWS: usize = 8192;
pub(crate) const MAX_INPUTS: usize = MAX_VIEWS * 5;
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);
pub(crate) type SharedFigure = Rc<RefCell<FigureSessionState>>;
pub(crate) struct FigureSessionState {
    #[cfg(feature = "text")]
    pub text: crate::text_authority::SharedText,
    pub owner: u64,
    pub inputs: FigureInputs<Declaration>,
    closed: bool,
}
impl FigureSessionState {
    pub(crate) fn create() -> PyResult<SharedFigure> {
        let owner = NEXT_OWNER
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|_| value("Figure owner identity exhausted"))?;
        Ok(Rc::new(RefCell::new(Self {
            #[cfg(feature = "text")]
            text: Default::default(),
            owner,
            inputs: FigureInputs::new(owner, MAX_INPUTS).map_err(value)?,
            closed: false,
        })))
    }
    pub(crate) fn ensure_open(&self) -> PyResult<()> {
        if self.closed {
            Err(value("Figure session closed"))
        } else {
            Ok(())
        }
    }
}
#[pyclass(unsendable, module = "matplotlib_gx._native")]
pub(crate) struct NativeFigureSession {
    pub(crate) state: SharedFigure,
}
#[pymethods]
impl NativeFigureSession {
    #[new]
    fn new() -> PyResult<Self> {
        Ok(Self {
            state: FigureSessionState::create()?,
        })
    }
    #[pyo3(signature=(aspect=None, zoom=1.0, vertical_axis=2))]
    fn normalize_box_aspect(
        &self,
        aspect: Option<[f64; 3]>,
        zoom: f64,
        vertical_axis: usize,
    ) -> PyResult<[f64; 3]> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?
            .ensure_open()?;
        matplotlib_gx_core::solve::camera3d::standard::normalize_box_aspect(
            aspect,
            zoom,
            vertical_axis,
        )
        .map_err(|e| value(format!("box aspect: {e:?}")))
    }
    #[pyo3(signature=(aspect=None, zoom=1.0, vertical_axis=2))]
    fn box_aspect_declaration(
        &self,
        aspect: Option<[f64; 3]>,
        zoom: f64,
        vertical_axis: usize,
    ) -> PyResult<([f64; 3], [f64; 3])> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        if vertical_axis > 2 {
            return Err(value("invalid vertical axis"));
        }
        let canonical =
            matplotlib_gx_core::solve::camera3d::standard::normalize_box_aspect(aspect, zoom, 2)
                .map_err(|e| value(format!("box aspect: {e:?}")))?;
        let stored = std::array::from_fn(|i| canonical[(i + vertical_axis + 1) % 3]);
        Ok((canonical, stored))
    }
    fn query_navigation<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        let id = crate::protocol::view_id(&crate::protocol::required(declaration, "view")?)?;
        let operation: String = crate::protocol::required(declaration, "operation")?.extract()?;
        match state.inputs.input(id).map_err(value)? {
            Declaration::View(view)
                if matches!(operation.as_str(), "event_point" | "event_bounds")
                    || view.kind == matplotlib_gx_core::model::composition::ViewKind::Scene3d => {}
            _ => return Err(value("navigation requires a live scene3d view")),
        }
        crate::navigation_protocol::query(py, declaration)
    }
    fn query_standard_camera<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?
            .ensure_open()?;
        let request = crate::camera_protocol::standard_camera(declaration)?;
        let query = matplotlib_gx_core::solve::camera3d::standard::solve_standard_camera3d(request)
            .map_err(|e| value(format!("standard camera: {e:?}")))?;
        let result = PyDict::new(py);
        result.set_item("matrix", query.matrix)?;
        result.set_item("inverse_matrix", query.inverse)?;
        result.set_item("view_basis", query.basis)?;
        Ok(result)
    }
    #[cfg(feature = "text")]
    fn query_axis_layout<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        crate::axis_layout_protocol::query(py, declaration)
    }
    #[cfg(feature = "text")]
    fn wrap_text(
        slf: PyRef<'_, Self>,
        text: &str,
        width: f64,
        measure: &Bound<'_, PyAny>,
    ) -> PyResult<String> {
        slf.state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?
            .ensure_open()?;
        // Release both RefCell and PyO3 receiver borrows before user callbacks.
        drop(slf);
        crate::text_wrapping_protocol::wrap(text, width, measure)
    }
    #[cfg(feature = "text")]
    fn compose_text(
        &self,
        description: &Bound<'_, PyDict>,
    ) -> PyResult<crate::text_composition_protocol::CompositionOutput> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?
            .ensure_open()?;
        crate::text_composition_protocol::query(description)
    }
    #[cfg(feature = "text")]
    fn configure_fonts(&self, font_file: String, font_sha256: String) -> PyResult<()> {
        let text = self.text_authority()?;
        crate::text_authority::borrow_text(&text)?.configure_primary(font_file, font_sha256)?;
        Ok(())
    }
    #[cfg(feature = "text")]
    fn configure_scientific_fonts(
        &self,
        fonts: Vec<crate::text_authority::MetricFont>,
    ) -> PyResult<()> {
        let text = self.text_authority()?;
        crate::text_authority::borrow_text(&text)?.configure_metrics(fonts)?;
        Ok(())
    }
    #[cfg(feature = "text")]
    fn measure_text(&self, text: &str, size_points: f64, dpi: f64) -> PyResult<(f64, f64, f64)> {
        let owner = self.text_authority()?;
        crate::text_authority::borrow_text(&owner)?.measure_text(text, size_points, dpi)
    }
    #[cfg(feature = "text")]
    fn declared_font_height(
        &self,
        font: crate::text_authority::MetricFont,
        size_points: f64,
        dpi: f64,
    ) -> PyResult<Option<(f64, f64, f64)>> {
        let text = self.text_authority()?;
        crate::text_authority::borrow_text(&text)?.declared_font_height(font, size_points, dpi)
    }
    #[cfg(feature = "text")]
    fn font_height_metrics(&self, size_points: f64, dpi: f64) -> PyResult<(f64, f64, f64)> {
        let text = self.text_authority()?;
        crate::text_authority::borrow_text(&text)?.font_height_metrics_impl(size_points, dpi)
    }
    #[cfg(feature = "text")]
    #[pyo3(signature=(text,size_points,dpi,family,quad_candidates,fonts=None))]
    fn measure_scientific(
        &self,
        text: &str,
        size_points: f64,
        dpi: f64,
        family: &str,
        quad_candidates: Vec<(usize, u32)>,
        fonts: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<crate::text_scientific_protocol::ScientificOutput> {
        let owner = self.text_authority()?;
        crate::text_authority::borrow_text(&owner)?.measure_scientific_impl(
            text,
            dpi,
            size_points,
            family,
            quad_candidates,
            fonts,
        )
    }
    #[cfg(feature = "text")]
    fn layout_text(
        &self,
        description: &Bound<'_, PyDict>,
        dpi: f64,
    ) -> PyResult<crate::text_layout_protocol::TextLayoutOutput> {
        let text = self.text_authority()?;
        crate::text_authority::borrow_text(&text)?.layout_text_impl(description, dpi)
    }
    #[cfg(feature = "text")]
    fn text_stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let text = self.text_authority()?;
        let text = crate::text_authority::borrow_text(&text)?;
        let result = PyDict::new(py);
        result.set_item("font_generation", text.generation)?;
        result.set_item("font_configured", text.service.is_some())?;
        if text.service.is_some() {
            let service = text.service_mut()?;
            result.set_item("shaping_calls", service.shaping_calls())?;
            result.set_item("numeric_calls", service.numeric_calls())?;
        }
        Ok(result)
    }
    fn query_tick_selection<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        crate::axis_tick_protocol::query(py, declaration)
    }
    fn query_autoscale<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        crate::autoscale_protocol::query(py, declaration)
    }
    fn query_limits<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        crate::range_setter_protocol::query(py, declaration)
    }
    fn query_aspect<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        crate::aspect_protocol::query(py, declaration)
    }
    fn query_axis<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?;
        state.ensure_open()?;
        crate::axis_protocol::query(py, declaration)
    }
    fn query_camera<'py>(
        &self,
        py: Python<'py>,
        declaration: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already borrowed"))?
            .ensure_open()?;
        let request = crate::camera_protocol::camera(declaration)?;
        let camera = matplotlib_gx_core::solve::camera3d::solve_camera3d(request)
            .map_err(|e| value(format!("camera: {e:?}")))?;
        let result = PyDict::new(py);
        result.set_item("matrix", camera.data_to_clip_matrix())?;
        result.set_item(
            "inverse_matrix",
            camera
                .inverse_matrix()
                .map_err(|e| value(format!("camera inverse: {e:?}")))?,
        )?;
        let view = camera.view_matrix();
        let basis: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| view[r][c]));
        result.set_item("view_basis", basis)?;
        Ok(result)
    }
    fn identity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?;
        state.ensure_open()?;
        let result = PyDict::new(py);
        result.set_item("owner", state.owner)?;
        result.set_item("input_revision", state.inputs.revision().value())?;
        result.set_item(
            "accepted_input_revision",
            state.inputs.accepted_revision().map(|r| r.value()),
        )?;
        Ok(result)
    }
    fn input_status<'py>(
        &self,
        py: Python<'py>,
        id: (u64, u32, u64),
    ) -> PyResult<Bound<'py, PyDict>> {
        let state = self
            .state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?;
        crate::figure_inputs::status(&state, py, id)
    }
    fn close(&mut self) -> PyResult<()> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| value("Figure session already borrowed"))?;
        #[cfg(feature = "text")]
        let text = state.text.clone();
        #[cfg(feature = "text")]
        let mut text = crate::text_authority::borrow_text(&text)?;
        state.inputs.close();
        #[cfg(feature = "text")]
        {
            text.service = None;
        }
        state.closed = true;
        Ok(())
    }
    fn transition_views(
        &mut self,
        removed: Vec<(u64, u32, u64)>,
        kinds: Vec<String>,
    ) -> PyResult<Vec<(u64, u32, u64)>> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::transition(
            &mut *self
                .state
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            removed,
            kinds,
        )
    }
    fn allocate_views(&mut self, kinds: Vec<String>) -> PyResult<Vec<(u64, u32, u64)>> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::allocate(
            &mut *self
                .state
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            kinds,
        )
    }
    fn release_views(&mut self, ids: Vec<(u64, u32, u64)>) -> PyResult<()> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::release(
            &mut *self
                .state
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
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::create_range(
            &mut *self
                .state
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
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::update_range(
            &mut *self
                .state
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
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::update_data(
            &mut *self
                .state
                .try_borrow_mut()
                .map_err(|_| value("Figure session already borrowed"))?,
            expected_revision,
            declarations,
        )
    }
    fn update_camera_inputs(
        &mut self,
        expected_revision: u64,
        declarations: &Bound<'_, pyo3::types::PyList>,
    ) -> PyResult<u64> {
        crate::figure_inputs::cameras::update(&self.state, expected_revision, declarations)
    }
    fn query_range_input<'py>(
        &self,
        py: Python<'py>,
        id: (u64, u32, u64),
    ) -> PyResult<Bound<'py, PyDict>> {
        self.state
            .try_borrow()
            .map_err(|_| value("Figure session already mutably borrowed"))?
            .ensure_open()?;
        crate::figure_inputs::query_range(
            &*self
                .state
                .try_borrow()
                .map_err(|_| value("Figure session already mutably borrowed"))?,
            py,
            id,
        )
    }
}
