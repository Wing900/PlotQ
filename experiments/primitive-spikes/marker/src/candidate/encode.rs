//! Encode: one ordered marker frame into the route's pass.
//!
//! The encoder borrows the pass, the pipeline and the per-Collection resources.
//! It submits nothing, commits nothing and reads back nothing; the driver owns
//! the frame transaction.
//!
//! # Draw shape
//!
//! - M1 and M2 draw `4` vertices as a triangle strip, instanced once per
//!   marker, with `instance_index` selecting the descriptor. One draw per
//!   Collection.
//! - M0 draws an indexed triangle list, instanced once per marker. Because each
//!   shape has its own mesh, the driver sorts instances by shape and the
//!   encoder emits one `draw_indexed` per shape run.
//!
//! # Depth
//!
//! The depth value comes from the vertex stage (`1 - (rank+1)/RANK_CAP`), so the
//! encoder must leave the viewport depth range at `[0, 1]`. The stroke route's
//! `flush_batch` resets it before an instanced batch for the same reason; this
//! encoder does the same so a marker batch after a per-artist line cannot
//! inherit a narrowed range.

use super::pipeline::INSTANCE_STRIDE_BYTES;
use super::request::MarkerError;
use super::resources::InstanceResources;

/// One Collection's drawable state for a frame.
pub struct MarkerDraw<'a> {
    /// Resident resources.
    pub resources: &'a InstanceResources,
    /// Instance count this Collection draws.
    pub instance_count: u32,
    /// Index count for the M0 arm, `0` for the SDF arms.
    pub index_count: u32,
    /// Scissor rectangle in framebuffer space.
    pub scissor: [u32; 4],
    /// Whether the Collection is visible at all.
    pub visible: bool,
    /// Shape runs for the M0 arm, one entry per shape:
    /// `[first_instance, instance_count, first_index, index_count]`.
    pub shape_runs: Vec<[u32; 4]>,
}

/// Counters from one encoded frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EncodeStats {
    /// Draw calls encoded.
    pub draws: u32,
    /// Collections skipped because they were invisible or empty.
    pub skipped: u32,
    /// Instances submitted across all draws.
    pub instances: u64,
    /// Vertices the vertex stage is asked for, when the arm can state it.
    pub vertex_invocations: u64,
    /// Triangles the rasteriser is asked for, when the arm can state it.
    pub triangles: u64,
    /// Scissor changes applied.
    pub scissor_changes: u32,
}

/// Encode every Collection of one frame in painter order.
///
/// `viewport` is the target size in physical pixels; the encoder sets it once
/// with a `[0, 1]` depth range so an instanced batch never inherits a narrowed
/// range from a per-artist draw.
///
/// # Errors
///
/// [`MarkerError::Pipeline`] when the arm's pipeline or buffer is missing.
pub fn encode_frame(
    pass: &mut wgpu::RenderPass<'_>,
    viewport: [f32; 2],
    mesh_pipeline: Option<&wgpu::RenderPipeline>,
    sdf_pipeline: Option<&wgpu::RenderPipeline>,
    vertex_buffer_pipeline: Option<&wgpu::RenderPipeline>,
    use_vertex_buffer: bool,
    artists: &[MarkerDraw<'_>],
) -> Result<EncodeStats, MarkerError> {
    let mut stats = EncodeStats::default();
    pass.set_viewport(0.0, 0.0, viewport[0], viewport[1], 0.0, 1.0);
    let mut current: Option<[u32; 4]> = None;
    let mut pipeline_set = 0_u8;
    for artist in artists {
        if !artist.visible || artist.instance_count == 0 {
            stats.skipped += 1;
            continue;
        }
        let Some(bind_group) = artist.resources.bind_group() else {
            stats.skipped += 1;
            continue;
        };
        if current != Some(artist.scissor) {
            pass.set_scissor_rect(
                artist.scissor[0],
                artist.scissor[1],
                artist.scissor[2],
                artist.scissor[3],
            );
            current = Some(artist.scissor);
            stats.scissor_changes += 1;
        }
        if artist.index_count > 0 {
            let Some(pipeline) = mesh_pipeline else {
                return Err(MarkerError::Pipeline("mesh pipeline missing".into()));
            };
            if pipeline_set != 1 {
                pass.set_pipeline(pipeline);
                pipeline_set = 1;
            }
            pass.set_bind_group(0, bind_group, &[]);
            let Some(indices) = artist.resources.mesh_index_buffer() else {
                stats.skipped += 1;
                continue;
            };
            pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
            for run in &artist.shape_runs {
                pass.draw_indexed(run[2]..run[2] + run[3], 0, run[0]..run[0] + run[1]);
                stats.draws += 1;
                stats.instances += u64::from(run[1]);
                stats.triangles += u64::from(run[1]) * u64::from(run[3] / 3);
            }
        } else if use_vertex_buffer {
            let Some(pipeline) = vertex_buffer_pipeline else {
                return Err(MarkerError::Pipeline(
                    "vertex-buffer pipeline missing".into(),
                ));
            };
            if pipeline_set != 2 {
                pass.set_pipeline(pipeline);
                pipeline_set = 2;
            }
            pass.set_bind_group(0, bind_group, &[]);
            let Some(buffer) = artist.resources.instance_buffer() else {
                stats.skipped += 1;
                continue;
            };
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..4, 0..artist.instance_count);
            stats.draws += 1;
            stats.instances += u64::from(artist.instance_count);
            stats.vertex_invocations += u64::from(artist.instance_count) * 4;
            stats.triangles += u64::from(artist.instance_count) * 2;
        } else {
            let Some(pipeline) = sdf_pipeline else {
                return Err(MarkerError::Pipeline("sdf pipeline missing".into()));
            };
            if pipeline_set != 3 {
                pass.set_pipeline(pipeline);
                pipeline_set = 3;
            }
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..4, 0..artist.instance_count);
            stats.draws += 1;
            stats.instances += u64::from(artist.instance_count);
            stats.vertex_invocations += u64::from(artist.instance_count) * 4;
            stats.triangles += u64::from(artist.instance_count) * 2;
        }
    }
    Ok(stats)
}

/// Bytes one instance record occupies, for the driver's accounting.
pub const fn instance_bytes(count: u32) -> u64 {
    count as u64 * INSTANCE_STRIDE_BYTES
}

#[cfg(test)]
mod tests {
    use super::{EncodeStats, instance_bytes};

    #[test]
    fn instance_bytes_match_the_stride() {
        assert_eq!(instance_bytes(0), 0);
        assert_eq!(instance_bytes(1), 64);
        assert_eq!(instance_bytes(1000), 64_000);
    }

    #[test]
    fn encode_stats_start_at_zero() {
        let stats = EncodeStats::default();
        assert_eq!(stats.draws, 0);
        assert_eq!(stats.instances, 0);
    }
}
