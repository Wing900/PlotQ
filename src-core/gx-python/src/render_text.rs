//! Demand-sized resident text epoch for the first-profile Figure ABI.
//! A geometry/content epoch change replaces the overlay: its descriptors and
//! size-class chunks otherwise accumulate historical glyphs/fragmentation.
//! Stable frames and color changes reuse existing glyph resources.
use matplotlib_gx_core::render::{
    OffscreenRenderer,
    primitives::text::resident::{MIN_CHUNK, OverlayLabel},
};
use pyo3::{PyResult, exceptions::PyValueError};

#[derive(Default)]
pub(crate) struct TextResources {
    pub(crate) label_capacity: u32,
    pub(crate) instance_capacity: usize,
    labels: Vec<OverlayLabel>,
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
        let changed = self.labels.len() != labels.len()
            || self.labels.iter().zip(labels).any(|(a, b)| {
                a.shaped.text != b.shaped.text
                    || a.shaped.style != b.shaped.style
                    || a.pen_x.to_bits() != b.pen_x.to_bits()
                    || a.baseline_y.to_bits() != b.baseline_y.to_bits()
                    || a.turn != b.turn
            });
        if self.label_capacity != 0 && !changed {
            return Ok(());
        }
        let overflow = || PyValueError::new_err("text resource capacity overflow");
        let capacity = u32::try_from(labels.len())
            .map_err(|_| overflow())?
            .checked_next_power_of_two()
            .ok_or_else(overflow)?;
        // InstanceArena allocates one power-of-two chunk (minimum4) per label.
        // Size from actual shaped glyphs, including every repeated occurrence.
        let total = labels.iter().try_fold(0usize, |sum, label| {
            let chunk = label
                .shaped
                .glyph_count()
                .max(MIN_CHUNK)
                .checked_next_power_of_two()
                .ok_or_else(overflow)?;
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
        self.labels = labels.to_vec();
        Ok(())
    }
}
