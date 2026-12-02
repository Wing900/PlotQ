//! Demand-sized resident text capacity for the Figure ABI.
//! Existing core stores update text, position, glyph families and uniforms.
//! Rebuild only when the per-label size-class allocation changes, preventing
//! fragmentation without discarding the atlas for every changing value label.
use matplotlib_gx_core::render::{
    OffscreenRenderer,
    primitives::text::resident::{MIN_CHUNK, OverlayLabel},
};
use pyo3::{PyResult, exceptions::PyValueError};

#[derive(Default)]
pub(crate) struct TextResources {
    pub(crate) label_capacity: u32,
    pub(crate) instance_capacity: usize,
    chunks: Vec<usize>,
}
impl TextResources {
    pub(crate) fn prepare(
        &mut self,
        renderer: &mut OffscreenRenderer,
        labels: &[OverlayLabel],
    ) -> PyResult<()> {
        if labels.is_empty() {
            return Ok(());
        }
        let overflow = || PyValueError::new_err("text resource capacity overflow");
        let chunks: Vec<usize> = labels
            .iter()
            .map(|label| {
                label
                    .shaped
                    .glyph_count()
                    .max(MIN_CHUNK)
                    .checked_next_power_of_two()
                    .ok_or_else(overflow)
            })
            .collect::<PyResult<_>>()?;
        if self.label_capacity != 0 && self.chunks == chunks {
            return Ok(());
        }
        let capacity = u32::try_from(labels.len())
            .map_err(|_| overflow())?
            .checked_next_power_of_two()
            .ok_or_else(overflow)?;
        // InstanceArena allocates one power-of-two chunk (minimum4) per label.
        // Size from actual shaped glyphs, including every repeated occurrence.
        let total = chunks.iter().try_fold(0usize, |sum, &chunk| {
            sum.checked_add(chunk).ok_or_else(overflow)
        })?;
        let per_label = total.div_ceil(capacity as usize);
        let instances = (capacity as usize)
            .checked_mul(per_label)
            .ok_or_else(overflow)?;
        renderer
            .init_resident_text(capacity, 512, 2048, per_label)
            .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?;
        self.label_capacity = capacity;
        self.instance_capacity = instances;
        self.chunks = chunks;
        Ok(())
    }
}
