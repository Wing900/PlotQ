//! CPU atlas mirror for bounded texture-copy batching. Gaps in a merged region
//! retain existing masks; batching must never clear another resident glyph.
use super::pack::Placement;

#[derive(Debug, Default)]
pub(crate) struct MaskUploads {
    edge: u32,
    pixels: Vec<u8>,
}
impl MaskUploads {
    pub fn pack(
        &mut self,
        edge: u32,
        mut masks: Vec<(Placement, Vec<u8>)>,
    ) -> Vec<(Placement, Vec<u8>)> {
        if self.edge != edge {
            self.edge = edge;
            self.pixels = vec![0; edge as usize * edge as usize];
        }
        for (p, data) in &masks {
            for y in 0..p.height as usize {
                let dest = (p.y as usize + y) * edge as usize + p.x as usize;
                let src = y * p.width as usize;
                self.pixels[dest..dest + p.width as usize]
                    .copy_from_slice(&data[src..src + p.width as usize]);
            }
        }
        if masks.len() <= 16 {
            return masks;
        }
        masks.sort_unstable_by_key(|(p, _)| (p.y, p.x));
        let group_size = masks.len().div_ceil(16);
        masks
            .chunks(group_size)
            .map(|group| {
                let left = group.iter().map(|(p, _)| p.x).min().unwrap_or(0);
                let top = group.iter().map(|(p, _)| p.y).min().unwrap_or(0);
                let right = group
                    .iter()
                    .map(|(p, _)| p.x + p.width)
                    .max()
                    .unwrap_or(left);
                let bottom = group
                    .iter()
                    .map(|(p, _)| p.y + p.height)
                    .max()
                    .unwrap_or(top);
                let mut bytes =
                    Vec::with_capacity((right - left) as usize * (bottom - top) as usize);
                for y in top..bottom {
                    let start = y as usize * edge as usize + left as usize;
                    bytes.extend_from_slice(&self.pixels[start..start + (right - left) as usize]);
                }
                (
                    Placement {
                        x: left,
                        y: top,
                        width: right - left,
                        height: bottom - top,
                    },
                    bytes,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merging_regions_preserves_a_resident_mask_in_the_gap() {
        let mut cache = MaskUploads::default();
        cache.pack(
            64,
            vec![(
                Placement {
                    x: 1,
                    y: 0,
                    width: 1,
                    height: 1,
                },
                vec![77],
            )],
        );
        let masks = (0..17)
            .map(|i| {
                (
                    Placement {
                        x: i * 2,
                        y: 0,
                        width: 1,
                        height: 1,
                    },
                    vec![i as u8],
                )
            })
            .collect();
        let batch = cache.pack(64, masks);
        assert!(batch.len() <= 16);
        assert_eq!(batch[0].1[1], 77);
        for i in 0..17u32 {
            let (p, bytes) = batch
                .iter()
                .find(|(p, _)| p.x <= i * 2 && i * 2 < p.x + p.width)
                .expect("covered pixel");
            assert_eq!(bytes[(i * 2 - p.x) as usize], i as u8);
        }
    }
}
