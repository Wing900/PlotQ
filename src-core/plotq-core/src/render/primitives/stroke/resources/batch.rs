//! Instanced short-line cache and arena residency operations.

use super::*;

impl LineResources {
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn invalidate_legacy_residency(&mut self) {
        self.uniform_key = None;
        self.resident_runs.clear();
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn short_encoding(&self, revision: Revision) -> Option<short_cache::ShortEncoding> {
        self.short_encoding
            .as_ref()
            .filter(|encoding| encoding.revision == revision)
            .copied()
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn batch_source_current(&self, revision: Revision) -> bool {
        self.resident_data_revision == Some(revision)
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn remember_short(&mut self, encoding: short_cache::ShortEncoding) {
        self.short_encoding = Some(encoding);
    }

    #[cfg(feature = "experimental-depth")]
    pub(crate) fn batch_points_current(&self, revision: Revision, generation: u64) -> bool {
        self.buffers.is_none()
            && self.arena_lease.is_some()
            && self.resident_data_revision == Some(revision)
            && self.arena_upload_generation == Some(generation)
    }

    /// Limits the fused batch loop encodes with.
    ///
    /// The batch calls the same endpoint kernel the per-line path calls, so it
    /// must read the same limits.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn prepare_limits(&self) -> super::super::PrepareLimits {
        self.preparer.limits()
    }

    /// Take or grow this line's arena range for a batched write.
    ///
    /// A batched line keeps the same lease across frames when it still fits,
    /// exactly like the per-line path, so a steady-state frame allocates no
    /// arena range at all.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn reserve_batch_lease(
        &mut self,
        arena: &mut LineArena,
        frame_id: u64,
        need_points: u64,
    ) -> Result<LineLease, LineError> {
        if self.buffers.take().is_some() {
            self.arena_upload_generation = None;
        }
        let lease = match self.arena_lease {
            Some(lease) if lease.point_capacity >= need_points => lease,
            Some(lease) => {
                arena.release(frame_id, lease);
                let lease = arena.acquire(need_points)?;
                self.arena_lease = Some(lease);
                self.arena_upload_generation = None;
                lease
            }
            None => {
                let lease = arena.acquire(need_points)?;
                self.arena_lease = Some(lease);
                self.arena_upload_generation = None;
                lease
            }
        };
        Ok(lease)
    }

    /// Write one line's point bytes into the arena at its lease.
    ///
    /// Returns the bytes recorded. The write goes through the arena shadow when
    /// the frame merges point uploads, so a dense frame still emits one copy.
    #[cfg(feature = "experimental-depth")]
    pub(crate) fn write_batch_points(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        arena: &mut LineArena,
        lease: LineLease,
        payload: &[u8],
        data_revision: Revision,
    ) -> Result<u64, LineError> {
        if payload.is_empty() {
            return Ok(0);
        }
        if arena.merge_points() {
            arena.shadow_write(lease, payload)?;
        } else {
            uploads.write_sourced(
                queue,
                arena.points(),
                lease.point_offset * POINT_STRIDE_BYTES,
                payload,
                UploadSource::ArenaPoints,
            );
        }
        self.resident_axis = None;
        self.resident_data_revision = Some(data_revision);
        self.arena_upload_generation = Some(arena.generation());
        Ok(payload.len() as u64)
    }
}
