//! Native staged LUT initialization across explicit user channel callbacks.
use super::*;

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ColorTableBuilder {
    pending: Option<table::SegmentedBuilder>,
}
impl ColorTableBuilder {
    pub(super) fn new(count: isize, gamma: f64) -> PyResult<Self> {
        let rows = count
            .checked_add(3)
            .ok_or_else(|| PyValueError::new_err("Maximum allowed dimension exceeded"))?;
        let rows = usize::try_from(rows)
            .map_err(|_| PyValueError::new_err("negative dimensions are not allowed"))?;
        Ok(Self {
            pending: Some(table::SegmentedBuilder::with_rows(rows, gamma).map_err(error)?),
        })
    }
}
impl ColorTableBuilder {
    fn validate_shape(&self, shape: &[usize], length: usize) -> PyResult<()> {
        let pending = self
            .pending
            .as_ref()
            .ok_or_else(|| error("colormap initialization already published"))?;
        let first_axis = shape
            .iter()
            .position(|size| *size != 1)
            .unwrap_or(shape.len().saturating_sub(1));
        let broadcast_shape = &shape[first_axis..];
        if broadcast_shape.len() > 1 || (length != pending.count() && length != 1) {
            let dimensions = broadcast_shape
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",");
            return Err(PyValueError::new_err(format!(
                "could not broadcast input array from shape ({dimensions}{}) into shape ({},)",
                if broadcast_shape.len() == 1 { "," } else { "" },
                pending.count()
            )));
        }
        Ok(())
    }
}
#[pymethods]
impl ColorTableBuilder {
    fn validate_channel_values(&self, values: &Bound<'_, PyAny>) -> PyResult<()> {
        if let Ok(values) = values.extract::<PyRef<'_, super::lut_objects::ObjectLut>>() {
            return self.validate_shape(&values.values.shape, values.values.values.len());
        }
        let values = values.extract::<PyRef<'_, super::lut_stages::LutArray>>()?;
        self.validate_shape(
            &values.values.real().shape,
            values.values.real().values.len(),
        )
    }
    fn channel_values(
        &mut self,
        index: usize,
        values: &super::lut_stages::LutArray,
    ) -> PyResult<()> {
        self.validate_shape(
            &values.values.real().shape,
            values.values.real().values.len(),
        )?;
        let pending = self
            .pending
            .as_mut()
            .ok_or_else(|| error("colormap initialization already published"))?;
        let source = values.values.real();
        pending
            .set_values(
                index,
                &source.values.iter().map(|v| v.float()).collect::<Vec<_>>(),
            )
            .map_err(error)
    }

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
