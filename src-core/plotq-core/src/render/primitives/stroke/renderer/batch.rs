//! Fused serial batch preparation for the short-line support range.
//!
//! # Why this exists
//!
//! The per-line path walks several structures for every request: the dense
//! store, `LineResources::update_geometry` (a `LineResourcePlan`, a
//! `UniformKey`, a `LegacyLineWrite`, a run-range copy), `LineFramePlan::push_geometry`,
//! and a second painter-order pass in `LineFramePlan::build_instances` that
//! rebuilds descriptors. Each step is small; together they are the bookkeeping
//! half of a dense prepare.
//!
//! This module runs one serial loop over the requests in that support range and
//! writes point bytes into the arena shadow and an instance descriptor.
//! The ordered-depth consumer needs no per-artist uniform or run buffer. It builds no
//! `LineResourcePlan`, no `PendingLineUpdate`, no `LegacyLineWrite` and no
//! run-id payload.
//!
//! # Numerical identity
//!
//! Every point goes through `encode_points`, the same kernel the per-line path
//! runs, so the anchor, the duplicate collapse, the run split and the f64 error
//! budget are one implementation. The bytes this module writes are the bytes
//! the per-line path would write.
//!
//! # When it does not run
//!
//! A request leaves the batch when it is hidden, zero-width, dashed, capped
//! with anything but Butt, or when its prepared encoding is not exactly one
//! two-point run. A frame with no arena, instancing off, or a consumer other than ordered depth never enters this module. The decision is per request, so a mixed
//! frame prepares its short lines here and everything else the old way.

use std::ops::Range;

use super::super::frame::LineFramePlan;
use super::super::instanced::{InstanceDescriptor, srgb_to_linear};
use super::super::prepare::{encode_points, encoding_precision};
use super::super::resources::short_cache::ShortEncoding;
use super::super::resources::{LineResources, POINT_STRIDE_BYTES, finite_f32};
use super::super::{LineCap, LineError, LineRenderRequest, LineTargetInfo};
use crate::render::core::memory::arena::LineArena;
use crate::render::core::memory::upload::FrameUploads;

/// Everything the fused loop needs from the frame.
pub(super) struct BatchInput<'a> {
    /// Target size the frame is prepared for.
    pub(super) target: LineTargetInfo,
    /// Frame id the leases are retired at.
    pub(super) frame_id: u64,
    /// Arena the leases come from.
    pub(super) arena: &'a mut LineArena,
    /// Upload collector the point writes are recorded in.
    pub(super) uploads: &'a mut FrameUploads,
    /// Queue the non-merged point copies are issued on.
    pub(super) queue: &'a wgpu::Queue,
}

/// Final data consumed by an ordered-depth instance; no legacy payload.
pub(crate) struct BatchPrepared {
    pub(crate) point_bytes: u64,
    pub(crate) scanned_points: u64,
    pub(crate) descriptor: InstanceDescriptor,
}

/// Scratch the batch loop fills and the next frame reuses.
///
/// A dense frame prepares every line every frame, so the buffers keep their
/// capacity and a steady-state frame allocates nothing here.
#[derive(Default)]
pub(crate) struct BatchScratch {
    /// Encoded points of the line currently being prepared.
    points: Vec<[f32; 2]>,
    /// Runs of the line currently being prepared.
    runs: Vec<Range<u32>>,
    /// Packed point bytes of the line currently being prepared.
    bytes: Vec<u8>,
}

impl BatchScratch {
    /// Reuse the buffers for a new frame.
    pub(super) fn begin_frame(&mut self) {
        self.points.clear();
        self.runs.clear();
        self.bytes.clear();
    }
}

/// Prepare one request inside the fused loop.
///
/// Returns `Ok(None)` for every request the batch cannot own. The caller then
/// runs the per-line path, which performs the same validation and produces the
/// same typed error, so a rejected request is reported identically whichever
/// route handled it.
pub(super) fn prepare_one(
    resources: &mut LineResources,
    request: &LineRenderRequest<'_>,
    input: &mut BatchInput<'_>,
    scratch: &mut BatchScratch,
) -> Result<Option<BatchPrepared>, LineError> {
    let line = request.line;
    let style = line.style();
    if !style.visible || style.width_points == 0.0 || request.dash.is_some() {
        return Ok(None);
    }
    let appearance = request.appearance;
    if appearance.cap != LineCap::Butt || line.data().points().len() != 2 {
        return Ok(None);
    }
    let width_px = request.view.width_px(style.width_points)?;
    if width_px == 0.0 {
        return Ok(None);
    }
    let half_width = width_px * 0.5;
    if !half_width.is_finite() || half_width <= 0.0 {
        return Err(LineError::InvalidConfiguration { name: "half_width" });
    }
    let view = &request.view;
    let scale = view.scale();
    let limits = resources.prepare_limits();
    let source_count = line.data().points().len();
    if source_count > limits.max_points {
        return Err(LineError::LimitExceeded {
            resource: "input points",
            required: source_count as u64,
            limit: limits.max_points as u64,
        });
    }
    let revision = line.revisions().data;
    let stable_source = resources.batch_source_current(revision);
    let cached = resources.short_encoding(revision);
    let scanned_points = if cached.is_some() { 0 } else { 2 };
    let encoding = match cached {
        Some(encoding) => encoding,
        None => {
            scratch.points.clear();
            scratch.runs.clear();
            let scan = encode_points(
                line.data(),
                scale,
                limits,
                &mut scratch.points,
                &mut scratch.runs,
            )?;
            if scratch.points.len() != 2 || scratch.runs.len() != 1 {
                return Ok(None);
            }
            pack_points(&scratch.points, &mut scratch.bytes)?;
            let mut bytes = [0; 16];
            bytes.copy_from_slice(&scratch.bytes);
            ShortEncoding {
                revision,
                scan,
                bytes,
            }
        }
    };
    let scan = encoding.scan;
    encoding_precision(scan.anchor, scan.max_abs_local, view, limits.max_error_px)?;
    let anchor_offset = view.anchor_offset(scan.anchor);
    let encoded_anchor = [
        finite_f32(anchor_offset[0], "anchor_offset")?,
        finite_f32(anchor_offset[1], "anchor_offset")?,
    ];
    let encoded_scale = [
        finite_f32(scale[0], "scale")?,
        finite_f32(scale[1], "scale")?,
    ];
    let lease = resources.reserve_batch_lease(input.arena, input.frame_id, 2)?;
    let point_base = u32::try_from(lease.point_offset).map_err(|_| LineError::LimitExceeded {
        resource: "arena point base",
        required: lease.point_offset,
        limit: u64::from(u32::MAX),
    })?;
    let point_bytes = if resources.batch_points_current(revision, input.arena.generation()) {
        0
    } else {
        resources.write_batch_points(
            input.queue,
            input.uploads,
            input.arena,
            lease,
            &encoding.bytes,
            revision,
        )?
    };
    // Persist CPU encodings only once a revision survives into another prepare.
    // Continuously changing endpoints consume the immediate result, not a cache.
    if stable_source && cached.is_none() {
        resources.remember_short(encoding);
    }
    resources.invalidate_legacy_residency();
    let descriptor = InstanceDescriptor {
        anchor_offset: encoded_anchor,
        scale: encoded_scale,
        viewport: [input.target.width as f32, input.target.height as f32],
        half_width,
        point_base,
        color: [
            srgb_to_linear(style.color[0]),
            srgb_to_linear(style.color[1]),
            srgb_to_linear(style.color[2]),
            style.color[3],
        ],
        painter_rank: 0,
        pad0: 0,
        pad1: 0,
        pad2: 0,
    };
    Ok(Some(BatchPrepared {
        point_bytes,
        scanned_points,
        descriptor,
    }))
}

/// Push one batched line into the plan.
///
/// The descriptor's painter rank is stamped later, when the plan knows the draw
/// order; this only records the prepared values.
pub(super) fn push(
    plan: &mut LineFramePlan,
    slot: u32,
    request: &LineRenderRequest<'_>,
    prepared: BatchPrepared,
) {
    plan.push_batched(slot, request.line.id(), request.appearance, prepared);
}

/// Pack anchor-local points into the little-endian byte layout the shader reads.
fn pack_points(points: &[[f32; 2]], bytes: &mut Vec<u8>) -> Result<(), LineError> {
    let capacity = points
        .len()
        .checked_mul(POINT_STRIDE_BYTES as usize)
        .ok_or(LineError::LimitExceeded {
            resource: "point bytes",
            required: u64::MAX,
            limit: u64::MAX,
        })?;
    bytes.clear();
    bytes
        .try_reserve(capacity)
        .map_err(|_| LineError::AllocationFailed)?;
    for point in points {
        bytes.extend_from_slice(&point[0].to_le_bytes());
        bytes.extend_from_slice(&point[1].to_le_bytes());
    }
    if bytes.len() != capacity {
        return Err(LineError::InvalidConfiguration {
            name: "point encoding length",
        });
    }
    Ok(())
}

#[cfg(all(test, feature = "experimental-depth"))]
mod tests {
    use super::{BatchScratch, pack_points};
    use crate::render::primitives::stroke::resources::POINT_STRIDE_BYTES;

    #[test]
    fn packed_points_are_little_endian_pairs() {
        let points = [[1.0_f32, -2.0], [0.5, 4.0]];
        let mut bytes = Vec::new();
        let outcome = pack_points(&points, &mut bytes);
        assert!(outcome.is_ok());
        assert_eq!(bytes.len() as u64, 2 * POINT_STRIDE_BYTES);
        assert_eq!(&bytes[0..4], &1.0_f32.to_le_bytes());
        assert_eq!(&bytes[4..8], &(-2.0_f32).to_le_bytes());
        assert_eq!(&bytes[8..12], &0.5_f32.to_le_bytes());
        assert_eq!(&bytes[12..16], &4.0_f32.to_le_bytes());
    }

    #[test]
    fn packing_reuses_the_buffer_and_keeps_its_capacity() {
        let mut bytes = Vec::new();
        let first = pack_points(&[[1.0, 1.0], [2.0, 2.0]], &mut bytes);
        assert!(first.is_ok());
        let capacity = bytes.capacity();
        let second = pack_points(&[[3.0, 3.0], [4.0, 4.0]], &mut bytes);
        assert!(second.is_ok());
        assert_eq!(bytes.capacity(), capacity);
        assert_eq!(&bytes[0..4], &3.0_f32.to_le_bytes());
    }

    #[test]
    fn a_new_frame_clears_the_scratch_without_shrinking_it() {
        let mut scratch = BatchScratch::default();
        let filled = pack_points(&[[1.0, 1.0], [2.0, 2.0]], &mut scratch.bytes);
        assert!(filled.is_ok());
        let capacity = scratch.bytes.capacity();
        scratch.begin_frame();
        assert!(scratch.bytes.is_empty());
        assert!(scratch.points.is_empty());
        assert!(scratch.runs.is_empty());
        assert_eq!(scratch.bytes.capacity(), capacity);
    }
}
