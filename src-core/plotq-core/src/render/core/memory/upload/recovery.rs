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
        let mut textures: Vec<TextureRecoveryOwner> = Vec::new();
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
            textures.extend(older.textures.iter().map(|texture| TextureRecoveryOwner {
                target: texture.target.clone(),
                start: texture.start,
                len: texture.len,
                width: texture.width,
                height: texture.height,
                texel_bytes: texture.texel_bytes,
                pitch: texture.pitch,
            }));
        }
        for span in self
            .spans
            .iter()
            .filter(|span| !span.dropped && span.recover)
        {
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
        for texture in &self.textures {
            has_live_target = true;
            textures.push(TextureRecoveryOwner {
                target: texture.target.clone(),
                start: texture.start + shift,
                len: texture.len,
                width: texture.width,
                height: texture.height,
                texel_bytes: texture.texel_bytes,
                pitch: texture.pitch,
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
        self.pending = Some(UploadRecovery {
            bytes,
            copies,
            textures,
        });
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
    /// The slot is filled in ONE mapped window: the packed arena first, then
    /// every texture region at its aligned row pitch. The window is closed and
    /// the slot unmapped once, after every byte is written; the map callback
    /// the slot's recycling needs is registered after that, and one
    /// `copy_buffer_to_buffer` per live span and one `copy_buffer_to_texture`
    /// per live texture are encoded. Returns `false` when the work carries no
    /// free slot or the slot cannot be filled, so the caller can fall back to
    /// [`UploadRecovery::write_direct`]. Nothing here submits: the backend owns
    /// the submit that carries this encoder.
    pub(crate) fn stage_recovery(
        &mut self,
        work: &UploadRecovery,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        let used = work.staged_len();
        let Some(id) = self.acquire(used) else {
            #[cfg(test)]
            {
                self.stats.fallbacks += 1;
            }
            return false;
        };
        if !self.fill_slot(id, work) {
            #[cfg(test)]
            {
                self.stats.fallbacks += 1;
            }
            return false;
        }
        let Some(staging) = self.staging_buffer(id).cloned() else {
            return false;
        };
        for copy in &work.copies {
            encoder.copy_buffer_to_buffer(
                &staging,
                copy.start as u64,
                &copy.target,
                copy.offset,
                copy.len as u64,
            );
        }
        #[cfg(any(
            feature = "gpu-image",
            feature = "gpu-text",
            all(feature = "gpu", feature = "text")
        ))]
        let mut cursor = align_up(work.bytes.len() as u64);
        #[cfg(any(
            feature = "gpu-image",
            feature = "gpu-text",
            all(feature = "gpu", feature = "text")
        ))]
        for texture in &work.textures {
            encoder.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo {
                    buffer: &staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: cursor,
                        bytes_per_row: Some(u32::try_from(texture.pitch).unwrap_or(u32::MAX)),
                        rows_per_image: Some(texture.height),
                    },
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &texture.target.texture,
                    mip_level: 0,
                    origin: texture.target.origin,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: texture.width,
                    height: texture.height,
                    depth_or_array_layers: 1,
                },
            );
            cursor = align_up(cursor.saturating_add(texture.pitch * u64::from(texture.height)));
        }
        // Hand the slot to the submission that reads it, registering the
        // recycling callback exactly once, now that every byte is written.
        self.hand_off(id, encoder)
    }

    /// Fill slot `id` with the whole recovery layout in one mapped window.
    ///
    /// The arena goes first, then each texture region at its aligned pitch. The
    /// view is dropped and the buffer unmapped once, after the last byte, so no
    /// second `get_mapped_range_mut` ever runs against an unmapped buffer.
    fn fill_slot(&mut self, id: u64, work: &UploadRecovery) -> bool {
        let Some(index) = self.slots.iter().position(|slot| slot.id == id) else {
            return false;
        };
        if self.slots[index].state != SlotState::Free || !self.slots[index].mapped {
            return false;
        }
        let buffer = self.slots[index].buffer.clone();
        let Ok(mut view) = buffer.slice(..).get_mapped_range_mut() else {
            let slot = &mut self.slots[index];
            slot.mapped = false;
            slot.state = SlotState::Lost;
            return false;
        };
        view.slice(0..work.bytes.len()).copy_from_slice(&work.bytes);
        #[cfg(any(
            feature = "gpu-image",
            feature = "gpu-text",
            all(feature = "gpu", feature = "text")
        ))]
        let mut cursor = align_up(work.bytes.len() as u64);
        #[cfg(any(
            feature = "gpu-image",
            feature = "gpu-text",
            all(feature = "gpu", feature = "text")
        ))]
        for texture in &work.textures {
            cursor = write_texture_rows(
                &mut view,
                &work.bytes,
                texture.start,
                texture.width,
                texture.height,
                texture.texel_bytes,
                cursor,
                texture.pitch,
            );
        }
        drop(view);
        buffer.unmap();
        self.slots[index].mapped = false;
        true
    }

    /// Register the recycling callback and move slot `id` to `Submitted`.
    ///
    /// Called once, after the slot is filled and unmapped, by both the recovery
    /// path and the normal flush.
    pub(super) fn hand_off(&mut self, id: u64, encoder: &mut wgpu::CommandEncoder) -> bool {
        let Some(slot) = self.slots.iter_mut().find(|slot| slot.id == id) else {
            return false;
        };
        let generation = slot.generation.wrapping_add(1);
        slot.generation = generation;
        let sender = self.returned.clone();
        encoder.map_buffer_on_submit(&slot.buffer, wgpu::MapMode::Write, .., move |result| {
            let _ = sender.send((id, generation, result.is_ok()));
        });
        slot.state = SlotState::Submitted;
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
}
