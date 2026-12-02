//! Native staged LUT initialization across explicit user channel callbacks.
use super::*;

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ColorTableBuilder {
    pending: Option<table::SegmentedBuilder>,
}
impl ColorTableBuilder {
    pub(super) fn new(count: usize, gamma: f64) -> PyResult<Self> {
        Ok(Self {
            pending: Some(table::SegmentedBuilder::new(count, gamma).map_err(error)?),
        })
    }
}
#[pymethods]
impl ColorTableBuilder {
    fn channel(
        &mut self,
        index: usize,
        declaration: &Bound<'_, PyDict>,
        count: usize,
        gamma: f64,
    ) -> PyResult<()> {
        self.pending
            .as_mut()
            .ok_or_else(|| error("colormap initialization already published"))?
            .set_channel_at(index, count, gamma, &channel_declaration(declaration)?)
            .map_err(error)
    }

    #[pyo3(signature = (sentinels=None))]
    fn finish(&mut self, sentinels: Option<&Bound<'_, PyDict>>) -> PyResult<ColorTable> {
        let extremes = sentinels.map(extremes).transpose()?;
        let table = self
            .pending
            .take()
            .ok_or_else(|| error("colormap initialization already published"))?
            .finish(extremes)
            .map_err(error)?;
        Ok(ColorTable::new(table))
    }
}
