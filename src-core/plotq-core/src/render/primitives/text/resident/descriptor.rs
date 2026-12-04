//! Bounded glyph-family descriptors. Slots retain identity while referenced by
//! the current batch; reuse changes the generation carried by every instance.
use super::{DirtyRange, ResidentAtlas, ResidentGlyphKey, coalesce};
use crate::text::SubpixelBucket;
use std::collections::{HashMap, HashSet};

pub(crate) const DESCRIPTOR_BYTES: usize = 32;
pub(crate) const INVALID_HANDLE: u32 = u32::MAX;
pub(crate) const BUCKETS: [SubpixelBucket; 4] = [
    SubpixelBucket::Zero,
    SubpixelBucket::Quarter,
    SubpixelBucket::Half,
    SubpixelBucket::ThreeQuarter,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FamilyKey {
    pub key: ResidentGlyphKey,
    pub axis: bool,
}
impl FamilyKey {
    pub fn new(mut key: ResidentGlyphKey, axis: bool) -> Self {
        if axis {
            key.raster.x_bucket = SubpixelBucket::Zero;
        }
        Self { key, axis }
    }
    pub fn variants(self) -> impl Iterator<Item = ResidentGlyphKey> {
        (0..if self.axis { 4 } else { 1 }).map(move |i| {
            let mut k = self.key;
            if self.axis {
                k.raster.x_bucket = BUCKETS[i];
            }
            k
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(id: u16) -> FamilyKey {
        FamilyKey::new(
            ResidentGlyphKey {
                raster: crate::text::RasterKey {
                    face: Default::default(),
                    glyph_id: id,
                    font_size_bits: 12f32.to_bits(),
                    weight: 400,
                    x_bucket: SubpixelBucket::Zero,
                    y_bucket: SubpixelBucket::Zero,
                    flags: 0,
                },
                turn: 0,
            },
            true,
        )
    }
    #[test]
    fn reused_family_slot_rejects_old_generation() {
        let atlas = ResidentAtlas::new(64, 64).unwrap();
        let mut table = DescriptorTable::new(1);
        table
            .synchronize(&HashSet::from([key(1)]), &atlas, true)
            .unwrap();
        let old = table.handle(key(1)).unwrap();
        table
            .synchronize(&HashSet::from([key(2)]), &atlas, false)
            .unwrap();
        let new = table.handle(key(2)).unwrap();
        assert_eq!(old & 65535, new & 65535);
        assert_ne!(old >> 16, new >> 16);
        assert_eq!(table.rows[0].generation, new >> 16);
        assert!(table.handle(key(1)).is_none());
    }
    #[test]
    fn unchanged_families_stage_nothing_but_recovery_restages() {
        let atlas = ResidentAtlas::new(64, 64).unwrap();
        let mut table = DescriptorTable::new(2);
        let keys = HashSet::from([key(1)]);
        table.synchronize(&keys, &atlas, true).unwrap();
        assert!(table.synchronize(&keys, &atlas, false).unwrap().is_empty());
        let dirty = table.synchronize(&keys, &atlas, true).unwrap();
        assert_eq!(dirty, vec![DirtyRange::new(0, 4)]);
    }
    #[test]
    fn descriptor_capacity_is_bounded() {
        let atlas = ResidentAtlas::new(64, 64).unwrap();
        let mut table = DescriptorTable::new(1);
        assert!(
            table
                .synchronize(&HashSet::from([key(1), key(2)]), &atlas, true)
                .is_err()
        );
        assert_eq!(table.rows.len(), 4);
    }
    #[test]
    fn binding_checks_the_synchronized_atlas_generation() {
        let mut atlas = ResidentAtlas::new(64, 64).unwrap();
        let family = key(1);
        let slot = atlas.ensure(family.key, 3, 4, 0, 4).unwrap();
        let mut table = DescriptorTable::new(1);
        table
            .synchronize(&HashSet::from([family]), &atlas, true)
            .unwrap();
        let mut glyph = super::super::ResidentGlyphRef {
            key: family.key,
            slot_generation: slot.generation,
        };
        assert_eq!(table.binding(&glyph, true), table.handle(family));
        glyph.slot_generation = glyph.slot_generation.wrapping_add(1);
        assert_eq!(table.binding(&glyph, true), None);
        glyph.slot_generation = slot.generation;
        glyph.key.raster.x_bucket = SubpixelBucket::Quarter;
        assert_eq!(table.binding(&glyph, true), None);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct GlyphDescriptor {
    pub atlas_xy: [u32; 2],
    pub size: [u32; 2],
    pub bearing: [i32; 2],
    pub generation: u32,
    pub axis: u32,
}
impl GlyphDescriptor {
    pub fn bytes(self, out: &mut Vec<u8>) {
        for v in self.atlas_xy.into_iter().chain(self.size) {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        for v in self.bearing {
            out.extend_from_slice(&v.to_ne_bytes());
        }
        out.extend_from_slice(&self.generation.to_ne_bytes());
        out.extend_from_slice(&self.axis.to_ne_bytes());
    }
}

#[derive(Debug)]
pub(crate) struct DescriptorTable {
    map: HashMap<FamilyKey, u16>,
    generations: Vec<u16>,
    source_generations: Vec<[Option<u32>; 4]>,
    free: Vec<u16>,
    pub rows: Vec<GlyphDescriptor>,
    capacity: usize,
}
impl DescriptorTable {
    pub fn new(capacity: usize) -> Self {
        Self {
            map: HashMap::new(),
            generations: Vec::new(),
            source_generations: Vec::new(),
            free: Vec::new(),
            rows: Vec::new(),
            capacity: capacity.min(65535),
        }
    }
    #[cfg(test)]
    pub fn handle(&self, key: FamilyKey) -> Option<u32> {
        let slot = *self.map.get(&key)?;
        Some((u32::from(self.generations[slot as usize]) << 16) | u32::from(slot))
    }
    /// Validate against the atlas snapshot synchronized for this frame. One
    /// lookup binds both CPU atlas identity and the GPU descriptor generation.
    pub fn binding(&self, glyph: &super::ResidentGlyphRef, axis: bool) -> Option<u32> {
        let slot = *self.map.get(&FamilyKey::new(glyph.key, axis))?;
        let phase = if axis {
            match glyph.key.raster.x_bucket {
                SubpixelBucket::Zero => 0,
                SubpixelBucket::Quarter => 1,
                SubpixelBucket::Half => 2,
                SubpixelBucket::ThreeQuarter => 3,
            }
        } else {
            0
        };
        (self.source_generations[slot as usize][phase] == Some(glyph.slot_generation))
            .then_some((u32::from(self.generations[slot as usize]) << 16) | u32::from(slot))
    }
    pub fn synchronize(
        &mut self,
        keys: &HashSet<FamilyKey>,
        atlas: &ResidentAtlas,
        force: bool,
    ) -> Result<Vec<DirtyRange>, String> {
        let retired: Vec<_> = self
            .map
            .keys()
            .filter(|k| !keys.contains(k))
            .copied()
            .collect();
        for key in retired {
            let slot = self.map.remove(&key).expect("present family");
            self.free.push(slot);
        }
        let mut dirty = Vec::new();
        for &key in keys {
            let slot = match self.map.get(&key).copied() {
                Some(slot) => slot,
                None => {
                    let slot = if let Some(slot) = self.free.pop() {
                        self.generations[slot as usize] = self.generations[slot as usize]
                            .checked_add(1)
                            .ok_or("descriptor generation exhausted")?;
                        slot
                    } else {
                        if self.generations.len() >= self.capacity {
                            return Err("descriptor capacity exhausted".into());
                        }
                        let slot = self.generations.len() as u16;
                        self.generations.push(0);
                        self.source_generations.push([None; 4]);
                        self.rows
                            .resize(self.generations.len() * 4, GlyphDescriptor::default());
                        slot
                    };
                    self.map.insert(key, slot);
                    slot
                }
            };
            for (phase, k) in key.variants().enumerate() {
                let source = atlas.slot(&k);
                self.source_generations[slot as usize][phase] = source.map(|s| s.generation);
                let mut row = GlyphDescriptor {
                    generation: u32::from(self.generations[slot as usize]),
                    axis: u32::from(key.axis),
                    ..Default::default()
                };
                if let Some(s) = source {
                    row.atlas_xy = [s.placement.x, s.placement.y];
                    row.size = [s.placement.width, s.placement.height];
                    row.bearing = [i32::from(s.left), i32::from(s.top)];
                }
                let index = slot as usize * 4 + phase;
                if force || self.rows[index] != row {
                    self.rows[index] = row;
                    dirty.push(DirtyRange::new(index, index + 1));
                }
            }
        }
        Ok(coalesce(dirty))
    }
}
