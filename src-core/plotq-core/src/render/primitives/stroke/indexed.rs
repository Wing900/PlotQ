//! Reuse the live triangles of the two six-vertex strips on long open runs.
use super::{LineError, draw_ranges::vertex_range};
use std::ops::Range;
use wgpu::util::DeviceExt;

pub(super) const BLOCK: u32 = 8192;
const INDICES: u32 = BLOCK * 6;

#[derive(Clone, Copy)]
pub(super) enum Part {
    Segment,
    Join,
}

pub(super) fn eligible(run: &Range<u32>) -> bool {
    run.end - run.start >= 4 * BLOCK && run.end <= i32::MAX as u32 / 6
}

impl Part {
    // Segment k spans nodes k and k+1. Join k is centred at node k+1.
    // Endpoints have no joins. Adjacent blocks never repeat a live triangle.
    fn count(self, nodes: u32) -> u32 {
        nodes
            - match self {
                Self::Segment => 1,
                Self::Join => 2,
            }
    }

    pub(super) fn draws(self, nodes: u32) -> u32 {
        self.count(nodes).div_ceil(BLOCK)
    }

    pub(super) fn draw(
        self,
        pass: &mut wgpu::RenderPass<'_>,
        runs: &[Range<u32>],
        strip: &wgpu::RenderPipeline,
        triangles: &wgpu::RenderPipeline,
        indices: Option<&wgpu::Buffer>,
    ) -> Result<u64, LineError> {
        let mut current = None;
        let mut draws = 0;
        for run in runs {
            let indexed = eligible(run);
            if current != Some(indexed) {
                if indexed {
                    let buffer = indices.ok_or(LineError::InvalidConfiguration {
                        name: "line indices",
                    })?;
                    pass.set_pipeline(triangles);
                    pass.set_index_buffer(buffer.slice(..), wgpu::IndexFormat::Uint16);
                } else {
                    pass.set_pipeline(strip);
                }
                current = Some(indexed);
            }
            if !indexed {
                pass.draw(vertex_range(run.start, run.end)?, 0..1);
                draws += 1;
                continue;
            }
            draws += self.draw_blocks(pass, run, |_| true);
        }
        Ok(draws)
    }

    // The caller binds the shared triangle list and u16 index buffer.
    pub(super) fn draw_blocks(
        self,
        pass: &mut wgpu::RenderPass<'_>,
        run: &Range<u32>,
        include: impl Fn(u32) -> bool,
    ) -> u64 {
        let (first, base) = match self {
            Self::Segment => (0, run.start),
            Self::Join => (INDICES, run.start + 1),
        };
        let count = self.count(run.end - run.start);
        let mut draws = 0;
        for block in 0..count.div_ceil(BLOCK) {
            if include(block) {
                let offset = block * BLOCK;
                let len = (count - offset).min(BLOCK);
                pass.draw_indexed(first..first + len * 6, ((base + offset) * 6) as i32, 0..1);
                draws += 1;
            }
        }
        draws
    }
}

// Preserve the strip's alternating winding and diagonal. Vertex indices still
// address the original WGSL corners, including the next node's first pair.
const CORNERS: [[u16; 6]; 2] = [[4, 5, 6, 6, 5, 7], [2, 1, 3, 2, 3, 4]];
const _: () = assert!(BLOCK * 6 + 1 <= u16::MAX as u32);

pub(super) fn create(device: &wgpu::Device) -> Result<wgpu::Buffer, LineError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(INDICES as usize * 4)
        .map_err(|_| LineError::AllocationFailed)?;
    for pattern in CORNERS {
        for node in 0..BLOCK as u16 {
            for corner in pattern {
                bytes.extend_from_slice(&(node * 6 + corner).to_le_bytes());
            }
        }
    }
    Ok(
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("PlotQ solid line triangles"),
            usage: wgpu::BufferUsages::INDEX,
            contents: &bytes,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_blocks_preserve_live_strip_triangles() {
        for (part, pattern, first) in [(Part::Segment, CORNERS[0], 4), (Part::Join, CORNERS[1], 1)]
        {
            for nodes in [BLOCK, BLOCK + 1, BLOCK + 2, BLOCK + 3, 2 * BLOCK + 5] {
                let count = part.count(nodes);
                let mut emitted = 0;
                for block in 0..part.draws(nodes) {
                    for local in 0..BLOCK.min(count - block * BLOCK) {
                        let base = block * BLOCK * 6;
                        let indices = pattern.map(|corner| base + local * 6 + u32::from(corner));
                        let v = emitted * 6 + first;
                        let expected = if v % 2 == 0 {
                            [v, v + 1, v + 2, v + 2, v + 1, v + 3]
                        } else {
                            [v + 1, v, v + 2, v + 1, v + 2, v + 3]
                        };
                        assert_eq!(indices, expected);
                        emitted += 1;
                    }
                }
                assert_eq!(emitted, count);
            }
        }
    }
}
