//! Restore the device atlas after CPU packing grows and moves resident slots.

use super::{CacheFlags, OverlayError, PhaseB, ResidentText, TextService, rotate_mask};

impl ResidentText {
    pub(super) fn rebuild_grown_atlas(
        &mut self,
        device: &wgpu::Device,
        service: &mut TextService,
        staged: &mut PhaseB,
    ) -> Result<(), OverlayError> {
        if self.gpu.size() == self.atlas.size() {
            return Ok(());
        }
        // Old encoded frames retain their own texture through wgpu. Future
        // frames need a new texture and every resident mask at its new address.
        // This also repairs a growth whose earlier prepare was abandoned.
        self.device_state_valid = false;
        let residents = self.atlas.resident_slots();
        self.uncommitted_keys.clear();
        self.uncommitted_keys
            .extend(residents.iter().map(|(key, _)| *key));
        self.gpu.resize_texture(device, self.atlas.size())?;
        staged.masks.clear();
        for (key, slot) in residents {
            let raster = key.raster;
            let (image, _) = service
                .raster(
                    raster.face,
                    raster.glyph_id,
                    f32::from_bits(raster.font_size_bits),
                    raster.weight,
                    raster.x_bucket,
                    raster.y_bucket,
                    CacheFlags::from_bits_retain(raster.flags),
                )
                .map_err(|_| super::AtlasError::NotResident { key })?;
            let (width, height, data) =
                rotate_mask(key.turn, image.width, image.height, &image.data);
            if width != slot.placement.width || height != slot.placement.height {
                return Err(super::AtlasError::NotResident { key }.into());
            }
            staged.masks.push((slot.placement, data));
        }
        Ok(())
    }
}
