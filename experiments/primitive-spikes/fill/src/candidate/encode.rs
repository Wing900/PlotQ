//! Encode: one ordered fill frame into the route's pass.
//!
//! The encoder borrows the pass, the pipeline and the per-artist resources. It
//! submits nothing, commits nothing and reads back nothing; the driver owns the
//! frame transaction. Each artist is encoded in painter order with:
//!
//! 1. its own bind group, which binds the artist's point buffer, its index
//!    buffer and one 64-byte uniform block of the shared uniform buffer,
//! 2. its scissor (or the full target when it has no clip),
//! 3. one draw over its resident index list, which the vertex stage reads from
//!    a storage buffer.
//!
//! # Draw route
//!
//! [`DrawRoute::HardwareIndexed`] is the production shape: the point buffer
//! holds one record per ring point, the index buffer holds the triangle list,
//! and the primitive assembler applies it, so the vertex stage reads
//! `points[vertex_index]` directly.
//!
//! [`DrawRoute::StoragePull`] keeps the same point buffer and index buffer but
//! issues a plain `draw`, so the stage resolves `points[indices[vertex_index]]`
//! itself. The two are mutually exclusive by construction: a `draw_indexed`
//! whose shader also reads the index list would apply the list twice and hand
//! the stage the post-index vertex number, which is the misalignment this
//! spike hit before the routes were split.
//!
//! [`DrawRoute::Expanded`] drops the index list entirely: the point buffer
//! holds one record per triangle corner and the draw needs no index buffer.
//!
//! # Why the bind group is per artist
//!
//! An earlier revision bound the first artist's bind group once and relied on
//! the uniform buffer holding one block per artist. That is wrong: a bind group
//! names one uniform range at a fixed offset, so every draw read artist 0's
//! anchor and colour. The uniform block is therefore part of the bind group the
//! resource module builds, and the encoder rebinds whenever the artist changes.
//! The cost of that rebind is measured (see `bench/f2.json`), so the choice is
//! visible rather than assumed.

use super::pipeline::{FillUniform, UNIFORM_STRIDE_BYTES, uniform_offset};
use super::request::FillError;
use super::resources::FillResources;

/// How a frame draws its artists.
///
/// The three routes are the three real ways to get a triangle list to the
/// rasteriser. They differ in where the index list is applied:
///
/// | route | index applied by | point buffer holds |
/// |---|---|---|
/// | [`Self::HardwareIndexed`] | the primitive assembler | one record per ring point |
/// | [`Self::StoragePull`] | the vertex stage | one record per ring point |
/// | [`Self::Expanded`] | nobody, the list is already expanded | one record per triangle corner |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawRoute {
    /// `set_index_buffer` plus `draw_indexed`. The stage reads
    /// `points[vertex_index]` because the assembler already resolved the index.
    HardwareIndexed,
    /// Plain `draw`. The stage reads `points[indices[vertex_index]]` and
    /// resolves the index list itself.
    StoragePull,
    /// Plain `draw` over a point buffer that holds one record per triangle
    /// corner. The stage reads `points[vertex_index]` and no index list exists.
    Expanded,
}

impl DrawRoute {
    /// Stable name used in evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::HardwareIndexed => "hardware-indexed",
            Self::StoragePull => "storage-pull",
            Self::Expanded => "expanded",
        }
    }

    /// Vertex entry point this route uses.
    pub const fn vertex_entry(self) -> &'static str {
        match self {
            Self::HardwareIndexed => "vs_hw_indexed",
            Self::StoragePull => "vs_storage_pull",
            Self::Expanded => "vs_expanded",
        }
    }

    /// Pipeline label, so a validation error names the route.
    pub const fn pipeline_label(self) -> &'static str {
        match self {
            Self::HardwareIndexed => "PlotQ fill pipeline (hardware indexed)",
            Self::StoragePull => "PlotQ fill pipeline (storage pull)",
            Self::Expanded => "PlotQ fill pipeline (expanded)",
        }
    }

    /// Whether the route binds and draws through the index buffer.
    pub const fn uses_index_buffer(self) -> bool {
        matches!(self, Self::HardwareIndexed)
    }

    /// Point layout this route needs.
    pub const fn expansion(self) -> super::resources::ExpansionMode {
        match self {
            Self::Expanded => super::resources::ExpansionMode::Expanded,
            _ => super::resources::ExpansionMode::Indexed,
        }
    }
}

/// One artist's drawable state for a frame.
pub struct FillDraw<'a> {
    /// Resident mesh resources, including the bind group that names this
    /// artist's uniform block.
    pub resources: &'a FillResources,
    /// Scissor rectangle in framebuffer space, or the full target.
    pub scissor: [u32; 4],
    /// Whether the artist is visible at all.
    pub visible: bool,
}

/// Counters from one encoded frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EncodeStats {
    /// Draw calls encoded.
    pub draws: u32,
    /// Artists skipped because they were invisible or empty.
    pub skipped: u32,
    /// Vertices submitted across all draws.
    pub vertices: u64,
    /// Index-list entries submitted across all draws (zero on the expanded
    /// route, which has no index list).
    pub indices: u64,
    /// Uniform bytes written this encode.
    pub uniform_bytes: u64,
    /// Scissor changes applied.
    pub scissor_changes: u32,
    /// Bind group changes applied.
    pub bind_group_changes: u32,
}

/// Pack every artist's uniform block into one contiguous write.
///
/// The returned bytes are `required` long, zero-filled, with each artist's
/// 64-byte block copied into its own slot at `slot * UNIFORM_SLOT_BYTES`.
/// Slots are sparse and unordered, so a frame that binds slots 7 and 2 places
/// blocks at 1792 and 512 and leaves everything between zeroed. Writing into a
/// pre-sized zeroed range is what makes that safe: an unused slot reads as a
/// zeroed uniform rather than as a stale block from the previous frame, and an
/// out-of-order artist list cannot overwrite a block already placed.
pub fn pack_uniforms(artists: &[FillDraw<'_>], required: u64) -> Vec<u8> {
    let mut uniform_bytes = vec![0_u8; required as usize];
    for artist in artists {
        let offset = uniform_offset(artist.resources.uniform_slot()) as usize;
        let end = offset + UNIFORM_STRIDE_BYTES as usize;
        uniform_bytes[offset..end].copy_from_slice(&artist.resources.uniform().to_bytes());
    }
    uniform_bytes
}

/// Encode every artist of one frame in painter order.
///
/// `uniforms` must be a buffer with `artists.len() * UNIFORM_STRIDE_BYTES`
/// capacity and `UNIFORM | COPY_DST` usage; the driver owns it and reuses it
/// across frames. Each artist's resources must have been prepared with the
/// block index that matches its position in `artists`, so the bind group the
/// resource module built names the right 64 bytes.
///
/// # Errors
///
/// [`FillError::LimitExceeded`] when the uniform buffer is too small for the
/// frame, and [`FillError::AllocationFailed`] when an artist has no bind group
/// yet.
pub fn encode_frame(
    queue: &wgpu::Queue,
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    uniforms: &wgpu::Buffer,
    uniform_capacity_bytes: u64,
    route: DrawRoute,
    artists: &[FillDraw<'_>],
) -> Result<EncodeStats, FillError> {
    // The frame's uniform range is decided by the highest slot any artist uses,
    // not by the artist count. Slots are sparse and unordered: a frame may bind
    // slots 7 and 2 and nothing else, and the packing below must place each
    // block at its own offset rather than append blocks in iteration order.
    let highest_slot = artists
        .iter()
        .map(|artist| artist.resources.uniform_slot())
        .max();
    let required = highest_slot.map_or(0, |slot| uniform_offset(slot) + UNIFORM_STRIDE_BYTES);
    if required > uniform_capacity_bytes {
        return Err(FillError::LimitExceeded {
            resource: "fill uniform bytes",
            required,
            limit: uniform_capacity_bytes,
        });
    }
    let mut stats = EncodeStats::default();
    if required > 0 {
        let uniform_bytes = pack_uniforms(artists, required);
        queue.write_buffer(uniforms, 0, &uniform_bytes);
        stats.uniform_bytes = required;
    }
    pass.set_pipeline(pipeline);

    let mut current_scissor: Option<[u32; 4]> = None;
    let mut current_bind_group: Option<*const wgpu::BindGroup> = None;
    for artist in artists {
        if !artist.visible {
            stats.skipped += 1;
            continue;
        }
        let Some(bind_group) = artist.resources.bind_group() else {
            return Err(FillError::AllocationFailed);
        };
        let Some(vertex_count) = artist.resources.draw_vertex_count(route) else {
            stats.skipped += 1;
            continue;
        };
        if vertex_count == 0 {
            stats.skipped += 1;
            continue;
        }
        let identity = std::ptr::from_ref(bind_group);
        if current_bind_group != Some(identity) {
            pass.set_bind_group(0, bind_group, &[]);
            current_bind_group = Some(identity);
            stats.bind_group_changes += 1;
        }
        if current_scissor != Some(artist.scissor) {
            pass.set_scissor_rect(
                artist.scissor[0],
                artist.scissor[1],
                artist.scissor[2],
                artist.scissor[3],
            );
            current_scissor = Some(artist.scissor);
            stats.scissor_changes += 1;
        }
        match route {
            DrawRoute::HardwareIndexed => {
                let Some(index_buffer) = artist.resources.index_buffer() else {
                    return Err(FillError::AllocationFailed);
                };
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..vertex_count, 0, 0..1);
                stats.indices += u64::from(vertex_count);
            }
            DrawRoute::StoragePull => {
                pass.draw(0..vertex_count, 0..1);
                stats.indices += u64::from(vertex_count);
            }
            DrawRoute::Expanded => {
                pass.draw(0..vertex_count, 0..1);
            }
        }
        stats.draws += 1;
        stats.vertices += u64::from(vertex_count);
    }
    Ok(stats)
}

/// Encode a frame whose artists are all prepared, writing the uniform blocks
/// first and then binding each artist's own bind group.
///
/// This is the shape the driver uses: the caller hands in the per-artist
/// uniforms it already wrote into `FillResources`, so the encoder never invents
/// a uniform value.
pub fn encode_prepared(
    queue: &wgpu::Queue,
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    uniforms: &wgpu::Buffer,
    uniform_capacity_bytes: u64,
    route: DrawRoute,
    artists: &[FillDraw<'_>],
) -> Result<EncodeStats, FillError> {
    encode_frame(
        queue,
        pass,
        pipeline,
        uniforms,
        uniform_capacity_bytes,
        route,
        artists,
    )
}

/// Uniform block bytes for one artist, for callers that write the shared
/// uniform buffer themselves.
pub fn uniform_bytes(uniform: FillUniform) -> [u8; UNIFORM_STRIDE_BYTES as usize] {
    uniform.to_bytes()
}

#[cfg(test)]
mod tests {
    use super::UNIFORM_STRIDE_BYTES;
    use crate::candidate::pipeline::FillUniform;

    #[test]
    fn uniform_block_per_artist_is_64_bytes() {
        let uniform = FillUniform {
            anchor: [0.0, 0.0],
            viewport: [800.0, 600.0],
            color: [1.0, 0.0, 0.0, 1.0],
            depth: 0.5,
        };
        assert_eq!(uniform.to_bytes().len() as u64, UNIFORM_STRIDE_BYTES);
    }
}
