//! Renderer compatibility ABI delegates to the Figure CPU text authority.
pub(crate) use crate::text_layout_protocol::TextLayoutOutput;
use crate::{rendering::FigureRenderer, text_authority::borrow_text};
use pyo3::{prelude::*, types::PyDict};
impl FigureRenderer {
    pub(crate) fn font_height_metrics_impl(&mut self, size: f64) -> PyResult<(f64, f64, f64)> {
        borrow_text(&self.text)?.font_height_metrics_impl(size, self.dpi)
    }
    pub(crate) fn layout_text_impl(&mut self, d: &Bound<'_, PyDict>) -> PyResult<TextLayoutOutput> {
        borrow_text(&self.text)?.layout_text_impl(d, self.dpi)
    }
}
