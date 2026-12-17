//! Deferred run-id encoding and per-artist legacy writes.

use super::*;

impl RunIdPayload {
    /// Fill a reused payload buffer with this line's runs.
    ///
    /// `slot` is the per-line scratch the frame keeps between frames. It is
    /// cleared and refilled, so the allocation happens once per line, not once
    /// per frame.
    pub(super) fn fill(slot: &mut Vec<Range<u32>>, runs: &[Range<u32>], point_count: u32) -> Self {
        slot.clear();
        slot.extend_from_slice(runs);
        Self {
            runs: std::mem::take(slot),
            point_count,
        }
    }
}

impl RunIdPayload {
    /// Expand the runs into one `u32` run id per point.
    ///
    /// Called only from [`LineResources::finish_legacy`], so a slot an
    /// instanced batch draws pays the copy of `runs` and nothing more.
    fn encode(&self) -> Result<Vec<u8>, LineError> {
        let capacity = (self.point_count as usize)
            .checked_mul(RUN_ID_STRIDE_BYTES as usize)
            .ok_or(LineError::LimitExceeded {
                resource: "run id bytes",
                required: u64::MAX,
                limit: u64::MAX,
            })?;
        let mut bytes = Vec::new();
        bytes
            .try_reserve(capacity)
            .map_err(|_| LineError::AllocationFailed)?;
        for (index, run) in self.runs.iter().enumerate() {
            let run_id = u32::try_from(index).map_err(|_| LineError::LimitExceeded {
                resource: "run ids",
                required: index as u64,
                limit: u64::from(u32::MAX),
            })?;
            for _ in run.start..run.end {
                bytes.extend_from_slice(&run_id.to_le_bytes());
            }
        }
        if bytes.len() != capacity {
            return Err(LineError::InvalidConfiguration {
                name: "run id coverage",
            });
        }
        Ok(bytes)
    }
}

impl LineResources {
    /// Record the per-artist uniform and run-id writes for one prepared line.
    ///
    /// The frame calls this for every slot its instanced batch does not draw.
    /// A slot the batch covers keeps its geometry and point payload, which the
    /// batch reads, and never records the two writes it would not consume.
    /// Returns the run-id and uniform byte counts the frame's stats need.
    #[allow(unused_variables)]
    pub(crate) fn finish_legacy(
        &mut self,
        queue: &wgpu::Queue,
        legacy: LegacyLineWrite,
        uploads: &mut FrameUploads,
        arena: Option<&mut LineArena>,
    ) -> Result<(u64, u64), LineError> {
        let arena = arena.ok_or(LineError::InvalidConfiguration { name: "line arena" })?;
        let lease = legacy.lease;
        let mut run_id_bytes = 0_u64;
        let mut uniform_bytes = 0_u64;
        if let Some(payload) = legacy.run_ids {
            let run_ids = payload.encode()?;
            uploads.write_sourced(
                queue,
                arena.run_ids(),
                lease.point_offset * RUN_ID_STRIDE_BYTES,
                &run_ids,
                UploadSource::ArenaRunIds,
            );
            run_id_bytes = run_ids.len() as u64;
            self.resident_runs = payload.runs;
        }
        if let Some(input) = legacy.uniforms {
            let mut bytes = LineUniforms::new(input)?.to_bytes();
            if let Some(axis) = &self.resident_axis {
                let layout = if axis.cached.is_some() { 2u32 } else { 1 };
                bytes[68..72].copy_from_slice(&layout.to_le_bytes());
                bytes[72..76].copy_from_slice(&(axis.step as f32).to_le_bytes());
            }
            arena.note_uniform_write(lease.uniform_slot, &bytes);
            uploads.write_sourced(
                queue,
                arena.uniforms(),
                u64::from(LineArena::uniform_offset(lease.uniform_slot)),
                &bytes,
                UploadSource::Uniform,
            );
            self.uniform_key = Some(legacy.key);
            uniform_bytes = UNIFORM_BYTES;
        }
        Ok((run_id_bytes, uniform_bytes))
    }
}
