//! Raster dependencies and local layout. Motion never calls this module.
use super::super::{
    atlas::AtlasSlot,
    descriptor::{BUCKETS, FamilyKey},
};
use super::*;
use std::collections::HashMap;

pub(super) fn gpu_position(x: f64) -> bool {
    x.is_finite() && x.abs() <= 1_048_576.0
}

pub(super) fn exact_position(x: f64) -> bool {
    x.is_finite() && x.abs() <= 1_048_576.0 && f64::from(x as f32) == x
}
pub(super) fn axis_eligible(label: &OverlayLabel) -> bool {
    label.rotation.is_horizontal()
        && gpu_position(label.pen_x)
        && label.baseline_y.is_finite()
        && label
            .shaped
            .glyphs
            .iter()
            .all(|g| exact_position(g.x) && exact_position(g.y))
}

impl ResidentText {
    pub(super) fn collect_frame_keys(
        &mut self,
        service: &TextService,
        labels: &[OverlayLabel],
        modes: &[bool],
    ) -> Result<std::collections::HashSet<FamilyKey>, OverlayError> {
        let mut pending = std::mem::take(&mut self.pending_scratch);
        pending.clear();
        let mut families = std::collections::HashSet::new();
        for (index, label) in labels.iter().enumerate() {
            if let TextRotation::Quarter(turn) = label.rotation
                && turn > 3
            {
                return Err(OverlayError::UnsupportedTurn {
                    slot: label.id.slot,
                    turn,
                });
            }
            if !label.rotation.is_valid() {
                return Err(OverlayError::InvalidRotation {
                    slot: label.id.slot,
                });
            }
            for glyph in &label.shaped.glyphs {
                let bucket = if modes[index] {
                    SubpixelBucket::Zero
                } else if label.rotation.is_horizontal() {
                    pen_origin(label.pen_x, glyph.x).1
                } else {
                    SubpixelBucket::from_fraction(glyph.x)
                };
                let key = glyph_key(
                    service,
                    glyph,
                    &label.shaped.style,
                    bucket,
                    label.rotation.raster_turn(),
                );
                families.insert(FamilyKey::new(key, modes[index]));
            }
        }
        for &family in &families {
            pending.extend(family.variants());
        }
        self.frame_keys.clone_from(&pending);
        self.atlas.set_pending(pending);
        Ok(families)
    }

    pub(super) fn resolve_frame(
        &mut self,
        service: &mut TextService,
        labels: &[OverlayLabel],
        modes: &[bool],
    ) -> Result<PhaseB, OverlayError> {
        let mut glyphs_by_label = std::mem::take(&mut self.glyph_scratch);
        glyphs_by_label.resize_with(labels.len(), Vec::new);
        for glyphs in &mut glyphs_by_label {
            glyphs.clear();
        }
        let mut masks = Vec::new();
        let mut cache: HashMap<ResidentGlyphKey, Option<AtlasSlot>> = HashMap::new();
        let mut resolved_families: HashMap<FamilyKey, Option<(ResidentGlyphKey, AtlasSlot)>> =
            HashMap::new();
        for (index, label) in labels.iter().enumerate() {
            for glyph in &label.shaped.glyphs {
                let (integer, bucket) = if label.rotation.is_horizontal() {
                    pen_origin(label.pen_x, glyph.x)
                } else {
                    (
                        label.pen_x + glyph.x,
                        SubpixelBucket::from_fraction(glyph.x),
                    )
                };
                let phases: &[SubpixelBucket] = if modes[index] {
                    &BUCKETS
                } else {
                    std::slice::from_ref(&bucket)
                };
                let base_key = glyph_key(
                    service,
                    glyph,
                    &label.shaped.style,
                    if modes[index] {
                        SubpixelBucket::Zero
                    } else {
                        bucket
                    },
                    label.rotation.raster_turn(),
                );
                let family = FamilyKey::new(base_key, modes[index]);
                let first = if let Some(first) = resolved_families.get(&family) {
                    *first
                } else {
                    let mut first = None;
                    for &phase in phases {
                        let mut key = base_key;
                        key.raster.x_bucket = phase;
                        let slot = if let Some(slot) = cache.get(&key) {
                            *slot
                        } else {
                            let slot = if let Some(slot) = self.atlas.slot(&key) {
                                Some(slot)
                            } else {
                                let (image, _) = service
                                    .raster(
                                        key.raster.face,
                                        key.raster.glyph_id,
                                        f32::from_bits(key.raster.font_size_bits),
                                        key.raster.weight,
                                        phase,
                                        key.raster.y_bucket,
                                        CacheFlags::from_bits_retain(key.raster.flags),
                                    )
                                    .map_err(|_| AtlasError::NotResident { key })?;
                                let (width, height, data) =
                                    rotate_mask(key.turn, image.width, image.height, &image.data);
                                if width == 0 || height == 0 {
                                    None
                                } else {
                                    let grows = self.atlas.stats().grows;
                                    let slot = self.atlas.ensure(
                                        key,
                                        width,
                                        height,
                                        image.left.clamp(i32::from(i16::MIN), i32::from(i16::MAX))
                                            as i16,
                                        image.top.clamp(i32::from(i16::MIN), i32::from(i16::MAX))
                                            as i16,
                                    )?;
                                    if grows != self.atlas.stats().grows {
                                        cache.clear();
                                        resolved_families.clear();
                                    }
                                    self.uncommitted_keys.push(key);
                                    masks.push((slot.placement, data));
                                    Some(slot)
                                }
                            };
                            cache.insert(key, slot);
                            slot
                        };
                        if first.is_none() {
                            if let Some(slot) = slot {
                                first = Some((key, slot));
                            }
                        }
                    }
                    resolved_families.insert(family, first);
                    first
                };
                let Some((key, slot)) = first else { continue };
                let (x, y) = if label.rotation.is_arbitrary() {
                    (
                        glyph.x + f64::from(slot.left),
                        glyph.y - label.shaped.metrics.ascent_px + f64::from(slot.top),
                    )
                } else if modes[index] {
                    (glyph.x, glyph.y)
                } else {
                    let pen = if label.rotation.is_horizontal() {
                        integer - label.pen_x
                    } else {
                        glyph.x
                    };
                    let (x, y, _, _) = place_rotated(
                        label.rotation.raster_turn(),
                        pen,
                        glyph.y,
                        label.shaped.metrics.ascent_px,
                        slot.left,
                        slot.top,
                        slot.raster_width,
                        slot.raster_height,
                    );
                    (x, y)
                };
                glyphs_by_label[index].push(ResidentGlyph {
                    glyph_ref: ResidentGlyphRef {
                        key,
                        slot_generation: slot.generation,
                    },
                    x,
                    y,
                    advance_px: glyph.advance_px,
                });
            }
        }
        Ok(PhaseB {
            glyphs_by_label,
            masks,
        })
    }
}
