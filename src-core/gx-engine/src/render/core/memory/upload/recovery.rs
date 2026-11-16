//! Parked upload recovery claimed by a Backend Frame Coordinator.

use super::*;

impl FrameUploads {
    /// Park the current staged bytes as recovery work for the backend.
    ///
    /// Called by `begin_frame`, `abort_frame` and a failed `flush` when the
    /// previous transaction left unsubmitted work behind. The staging state
    /// is captured here; staging-slot acquisition is deliberately deferred
    /// until the backend claims the recovery. This prevents a later frame
    /// from acquiring a slot that parked work still intends to use. Nothing
    /// is encoded or submitted by this call.
    ///
    /// An earlier parked recovery that was never claimed is folded into the
    /// new work item: its bytes are prepended and its span start offsets are
    /// shifted, so one recovery submit delivers both transactions in the
    /// original write order. The older work item's slot, when it had one,
    /// is left for the pool to recycle and cannot leak: the collector still
    /// owns the record and the slot is never remapped while a submission may
    /// read it.
    pub(super) fn park_recovery(&mut self) {
        let older = self.pending.take().filter(|older| !older.is_empty());
        let shift = older
            .as_ref()
            .map(|older| align_up(older.bytes.len() as u64) as usize)
            .unwrap_or(0);
        if let Some(id) = self.flushed_slot.take()
            && let Some(slot) = self
                .slots
                .iter_mut()
                .find(|slot| slot.id == id && slot.state == SlotState::Submitted)
        {
            slot.state = SlotState::Lost;
        }
        let mut copies: Vec<RecoveryOwner> = Vec::new();
        let mut has_live_target = false;
        let mut bytes = Vec::with_capacity(shift + self.arena.len());
        if let Some(older) = older {
            has_live_target = true;
            bytes.extend_from_slice(&older.bytes);
            copies.extend(older.copies.iter().map(|copy| RecoveryOwner {
                target: copy.target.clone(),
                offset: copy.offset,
                start: copy.start,
                len: copy.len,
            }));
        }
        for span in self.spans.iter().filter(|span| !span.dropped) {
            let Some(target) = span.target.as_ref() else {
                continue;
            };
            has_live_target = true;
            copies.push(RecoveryOwner {
                target: target.clone(),
                offset: span.offset,
                start: span.start + shift,
                len: span.len,
            });
        }
        if !has_live_target {
            self.reset();
            return;
        }
        #[cfg(test)]
        {
            self.stats.reissues += 1;
        }
        bytes.resize(shift, 0);
        bytes.extend_from_slice(&self.arena);
        self.pending = Some(UploadRecovery { bytes, copies });
        self.reset();
    }

    /// Take the recovery work parked by `begin_frame`, `abort_frame` or a
    /// failed `flush`.
    ///
    /// `None` means no transaction left bytes behind. With `Some(work)` the
    /// backend frame coordinator owns the recovery: the named recovery
    /// submit in `backends::upload_recovery` stages the work through
    /// [`Self::stage_recovery`] and submits, or falls back to
    /// [`UploadRecovery::write_direct`] when the work carries no staging
    /// slot.
    pub(crate) fn take_recovery(&mut self) -> Option<UploadRecovery> {
        self.drain();
        self.pending.take()
    }

    /// Stage `work` into the collector's slot and encode its copies into
    /// `encoder`, the recovery submit path used by the backend.
    ///
    /// The slot is filled from `work.bytes`, the map callback the slot's
    /// recycling needs is registered here, and one `copy_buffer_to_buffer`
    /// per live span is encoded. Returns `false` when the work carries no
    /// free slot or the slot cannot be filled, so the caller can fall back to
    /// [`UploadRecovery::write_direct`]. Nothing here submits: the backend
    /// owns the submit that carries this encoder.
    pub(crate) fn stage_recovery(
        &mut self,
        work: &UploadRecovery,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        let used = align_up(work.bytes.len() as u64);
        let Some(id) = self.acquire(used) else {
            #[cfg(test)]
            {
                self.stats.fallbacks += 1;
            }
            return false;
        };
        if !self.submit_slot(id, encoder, work.bytes.len() as u64, &work.bytes) {
            #[cfg(test)]
            {
                self.stats.fallbacks += 1;
            }
            return false;
        }
        let Some(staging) = self.staging_buffer(id) else {
            return false;
        };
        for copy in &work.copies {
            encoder.copy_buffer_to_buffer(
                staging,
                copy.start as u64,
                &copy.target,
                copy.offset,
                copy.len as u64,
            );
        }
        true
    }

    /// The staging buffer of `id`, when the slot still exists.
    ///
    /// A recovery submit hands this buffer to its encoder; the slot record
    /// stays owned by the collector and is recycled by the completion
    /// callback the submit registers through this module.
    fn staging_buffer(&self, id: u64) -> Option<&wgpu::Buffer> {
        self.slots
            .iter()
            .find(|slot| slot.id == id)
            .map(|slot| &slot.buffer)
    }

    /// Hand slot `id` to the submission that reads it.
    ///
    /// The recovery submit cannot encode the map callback through the
    /// collector, so the backend asks for the hand-off here: the slot moves
    /// to `Submitted`, the generation advances and the callback target is
    /// the collector's channel.
    fn submit_slot(
        &mut self,
        id: u64,
        encoder: &mut wgpu::CommandEncoder,
        arena_len: u64,
        bytes: &[u8],
    ) -> bool {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == id) else {
            return false;
        };
        if slot.state != SlotState::Free || !slot.mapped {
            return false;
        }
        let Ok(mut view) = slot.buffer.slice(..).get_mapped_range_mut() else {
            slot.mapped = false;
            slot.state = SlotState::Lost;
            return false;
        };
        view.slice(0..arena_len as usize).copy_from_slice(bytes);
        drop(view);
        slot.buffer.unmap();
        slot.mapped = false;
        let generation = slot.generation.wrapping_add(1);
        slot.generation = generation;
        let sender = self.returned.clone();
        encoder.map_buffer_on_submit(&slot.buffer, wgpu::MapMode::Write, .., move |result| {
            let _ = sender.send((id, generation, result.is_ok()));
        });
        slot.state = SlotState::Submitted;
        true
    }
}
