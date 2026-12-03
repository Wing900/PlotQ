//! Renderer compatibility ABI delegates to the Figure CPU font authority.
pub(crate) use crate::text_authority::MetricFont;
pub(crate) use crate::text_scientific_protocol::ScientificOutput;
use crate::{rendering::FigureRenderer, text_authority::borrow_text};
use pyo3::{prelude::*, types::PyDict};
impl FigureRenderer {
    pub(crate) fn configure_scientific_fonts_impl(
        &mut self,
        fonts: Vec<MetricFont>,
    ) -> PyResult<()> {
        let generation = {
            let mut text = borrow_text(&self.text)?;
            text.configure_metrics(fonts)?;
            text.generation
        };
        self.sync_text_generation(generation);
        Ok(())
    }
    pub(crate) fn measure_scientific_impl(
        &mut self,
        text: &str,
        size: f64,
        family: &str,
        quad_candidates: Vec<(usize, u32)>,
        fonts: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<ScientificOutput> {
        borrow_text(&self.text)?.measure_scientific_impl(
            text,
            self.dpi,
            size,
            family,
            quad_candidates,
            fonts,
        )
    }
}
