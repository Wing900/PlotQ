//! Parameter-only preparation: no glyph traversal, raster lookup or instance diff.

use super::{
    Arc, DirtyRange, FrameState, LabelUniform, OverlayError, OverlayLabel, ResidentText, covered,
    plan_uploads,
};
use crate::render::primitives::text::resident::LABEL_UNIFORM_BYTES;

impl ResidentText {
    pub(super) fn frame_keys_are_resident(&self) -> bool {
        self.frame_keys.iter().all(|key| self.atlas.contains(key))
    }

    pub(super) fn pin_resident_frame(&mut self) {
        // submit() consumes pending. Even a zero-upload draw needs a new pin
        // for its own submission, independently of the preceding frame's fence.
        self.atlas.set_pending(self.frame_keys.clone());
    }

    pub(super) fn uniform_frame_matches(&self, labels: &[OverlayLabel]) -> bool {
        if !self.device_state_valid || labels.len() != self.store.live_count() {
            return false;
        }
        labels
            .iter()
            .zip(self.store.live_slots())
            .all(|(label, &slot)| {
                let Some(entry) = self.store.entry(slot) else {
                    return false;
                };
                let dx = label.pen_x - entry.uniform.pen_x;
                let dy = label.baseline_y - entry.uniform.baseline_y;
                label.id == entry.id
                    && label.id.slot == slot
                    && label.rotation.is_valid()
                    && self.rotation_of(slot).same_local_geometry(label.rotation)
                    && Arc::ptr_eq(&label.shaped, &entry.shaped)
                    && dx.is_finite()
                    && dy.is_finite()
                    && if self.axis_slots[slot as usize] {
                        super::glyphs::gpu_position(label.pen_x) && label.baseline_y.is_finite()
                    } else if !label.rotation.is_horizontal() {
                        label.pen_x.is_finite() && label.baseline_y.is_finite()
                    } else {
                        dx.fract() == 0.0 && dy.fract() == 0.0
                    }
            })
    }

    pub(super) fn prepare_uniform_frame(
        &mut self,
        queue: &wgpu::Queue,
        labels: &[OverlayLabel],
    ) -> Result<FrameState, OverlayError> {
        self.pin_resident_frame();
        let mut ranges = Vec::new();
        for label in labels {
            let uniform = LabelUniform {
                pen_x: label.pen_x,
                baseline_y: label.baseline_y,
                color: label.color,
                clip: label.clip,
                visible: 1,
                painter_rank: label.painter_rank,
            };
            let Some(entry) = self.store.entry(label.id.slot) else {
                continue;
            };
            if self.rotation_of(label.id.slot) == label.rotation
                && entry.uniform.geometry_eq(&uniform)
                && entry.uniform.color_eq(&uniform)
                && entry.uniform.painter_rank == uniform.painter_rank
            {
                continue;
            }
            // Both preparation routes use the same coordinate/clip mapping.
            self.labels[label.id.slot as usize] =
                self.uniform_for(&uniform, &entry.metrics, label.rotation);
            self.rotations[label.id.slot as usize] = label.rotation;
            self.store.update_uniform(label.id.slot, uniform);
            ranges.push(DirtyRange::new(
                label.id.slot as usize,
                label.id.slot as usize + 1,
            ));
        }
        let ranges = plan_uploads(ranges, 16);
        let bytes = (covered(&ranges) * LABEL_UNIFORM_BYTES) as u64;
        for range in &ranges {
            self.gpu.upload_labels(
                queue,
                &mut self.uploads,
                &self.labels,
                range.start,
                range.end,
            )?;
        }
        self.upload_calls += ranges.len() as u64;
        self.label_bytes += bytes;
        let mut state = self.stable_frame_state(labels.len());
        state.label_upload_bytes = bytes;
        state.upload_calls = ranges.len() as u64;
        state.label_uploads = ranges;
        Ok(state)
    }
}
