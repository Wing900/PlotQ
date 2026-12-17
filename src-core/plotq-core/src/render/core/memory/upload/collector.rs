//! Frame upload collection and transaction-facing operations.

use super::*;

impl FrameUploads {
    pub(crate) fn new() -> Self {
        let (returned, recycled) = mpsc::channel();
        Self {
            arena: Vec::new(),
            spans: Vec::new(),
            textures: Vec::new(),
            texture_bytes: 0,
            slots: Vec::new(),
            next_slot: 1,
            transaction: Transaction::default(),
            returned,
            recycled,
            device: None,
            flushed_slot: None,
            pending: None,
            writes: 0,
            trace: None,
            trace_ids: Vec::new(),
            next_trace_id: 1,
            copies: 0,
            last_flush: FlushOutcome::Nothing,
            #[cfg(all(
                feature = "test-hooks",
                feature = "experimental-depth",
                feature = "text"
            ))]
            refuse_next_flush: false,
            #[cfg(test)]
            stats: UploadCounters::default(),
        }
    }

    /// Open the transaction for `token` and hold its device until it is
    /// flushed or closed. Leftover staged bytes from the previous transaction
    /// are parked as recovery work for the backend to claim through
    /// [`Self::take_recovery`]; this call never submits.
    pub(crate) fn begin_frame(&mut self, token: FrameToken, device: &wgpu::Device) {
        if self.flushed_slot.is_some() || self.has_uploads() {
            self.park_recovery();
        }
        self.reset();
        self.transaction.begin(token);
        self.device = Some(device.clone());
    }

    /// Record one upload. Outside an open transaction this keeps the historical
    /// `Queue::write_buffer` behaviour so resource updates stay usable on their
    /// own.
    pub(crate) fn write(
        &mut self,
        queue: &wgpu::Queue,
        target: &wgpu::Buffer,
        offset: u64,
        bytes: &[u8],
    ) {
        self.write_sourced(queue, target, offset, bytes, UploadSource::Other);
    }

    /// Record one upload together with the preparation step that produced it.
    ///
    /// The source is only observable through [`Self::take_trace`]; it changes
    /// nothing about how the bytes are staged or copied.
    pub(crate) fn write_sourced(
        &mut self,
        queue: &wgpu::Queue,
        target: &wgpu::Buffer,
        offset: u64,
        bytes: &[u8],
        source: UploadSource,
    ) {
        if !self.transaction.is_open() {
            queue.write_buffer(target, offset, bytes);
            return;
        }
        self.record_write(target, offset, bytes, source, true);
    }

    /// Stage camera/sorting bytes whose CPU state is published only on submit.
    /// Unlike resident updates, cancellation must discard these spans. This
    /// never calls Queue::write_buffer, even for a foreign/closed transaction.
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) fn write_frame(
        &mut self,
        token: FrameToken,
        target: &wgpu::Buffer,
        offset: u64,
        bytes: &[u8],
    ) -> Result<(), FrameWriteError> {
        if !self.transaction.accepts_open(token) {
            return Err(FrameWriteError::ForeignToken);
        }
        if (bytes.len() as u64)
            .checked_add(self.staged_len())
            .is_none_or(|n| n > MAX_SLOT_BYTES)
        {
            return Err(FrameWriteError::Budget);
        }
        self.record_write(target, offset, bytes, UploadSource::Other, false);
        Ok(())
    }

    /// Last flush result, including an empty frame. Consumers with frame-local
    /// spans must defer rather than replay them through resident recovery.
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) fn last_flush(&self) -> FlushOutcome {
        self.last_flush
    }

    #[cfg(all(
        feature = "test-hooks",
        feature = "experimental-depth",
        feature = "text"
    ))]
    pub(crate) fn refuse_next_flush_for_probe(&mut self) {
        self.refuse_next_flush = true;
    }

    fn record_write(
        &mut self,
        target: &wgpu::Buffer,
        offset: u64,
        bytes: &[u8],
        source: UploadSource,
        recover: bool,
    ) {
        if bytes.is_empty() {
            return;
        }
        debug_assert!(offset.is_multiple_of(COPY_ALIGN), "upload offset alignment");
        debug_assert!(
            (bytes.len() as u64).is_multiple_of(COPY_ALIGN),
            "upload size alignment"
        );
        let start = align_up(self.arena.len() as u64) as usize;
        if start > self.arena.len() {
            self.arena.resize(start, 0);
        }
        self.arena.extend_from_slice(bytes);
        self.finish_span(target, offset, start, source, recover);
    }

    /// Fill the transaction's owned span in place, retaining recovery and trace semantics.
    pub(crate) fn generate_points(
        &mut self,
        queue: &wgpu::Queue,
        target: &wgpu::Buffer,
        offset: u64,
        len: usize,
        fill: impl FnOnce(&mut [u8]),
    ) {
        debug_assert!(offset.is_multiple_of(COPY_ALIGN) && (len as u64).is_multiple_of(COPY_ALIGN));
        if !self.transaction.is_open() {
            let mut bytes = vec![0; len];
            fill(&mut bytes);
            queue.write_buffer(target, offset, &bytes);
            return;
        }
        let start = align_up(self.arena.len() as u64) as usize;
        self.arena.resize(start + len, 0);
        fill(&mut self.arena[start..]);
        self.finish_span(target, offset, start, UploadSource::ArenaPoints, true);
    }

    fn finish_span(
        &mut self,
        target: &wgpu::Buffer,
        offset: u64,
        start: usize,
        source: UploadSource,
        recover: bool,
    ) {
        let bytes = &self.arena[start..];
        let payload = self.is_tracing().then(|| bytes.to_vec());
        let span = Span {
            target: Some(target.clone()),
            offset,
            start,
            len: bytes.len(),
            source,
            payload,
            dropped: false,
            recover,
        };
        self.note_trace(&span);
        self.spans.push(span);
        self.writes += 1;
    }

    /// Number of non-empty upload writes recorded for the current transaction.
    ///
    /// A write with an empty byte slice is not counted because it records no
    /// span and issues no copy. This is the real call count, not a byte-derived
    /// estimate.
    pub(crate) fn write_count(&self) -> u64 {
        self.writes
    }

    /// Stage `packed` into `texture` as one texture operation.
    ///
    /// `packed` is contiguous row-major data for `extent`, `width *
    /// texel_bytes` bytes per row with no padding; the flush pads each row to
    /// [`COPY_BYTES_PER_ROW_ALIGNMENT`] when it encodes the copy.
    ///
    /// The operation joins the frame's existing transaction: it shares the
    /// staging slot, the [`FrameToken`] and the abort/recovery bookkeeping with
    /// buffer spans. Outside an open transaction the bytes are written straight
    /// to the queue, matching the historical buffer behaviour.
    ///
    /// # Errors
    ///
    /// A region or frame above [`MAX_TEXTURE_FRAME_BYTES`], or a frame above
    /// [`MAX_TEXTURE_OPERATIONS`], is rejected before any byte is staged, so a
    /// rejected operation cannot leave a half-recorded frame behind.
    #[cfg(any(
        feature = "gpu-image",
        feature = "gpu-text",
        all(feature = "gpu", feature = "text")
    ))]
    pub(crate) fn write_texture_region(
        &mut self,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        origin: wgpu::Origin3d,
        extent: wgpu::Extent3d,
        packed: &[u8],
        texel_bytes: u32,
    ) -> Result<(), UploadRejected> {
        if extent.width == 0 || extent.height == 0 || packed.is_empty() {
            return Ok(());
        }
        let Some(pitch) = texture_row_pitch(extent.width, texel_bytes) else {
            return Err(UploadRejected::RowTooWide {
                width: extent.width,
                texel_bytes,
            });
        };
        if !self.transaction.is_open() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin,
                    aspect: wgpu::TextureAspect::All,
                },
                packed,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(extent.width * texel_bytes),
                    rows_per_image: Some(extent.height),
                },
                extent,
            );
            return Ok(());
        }
        let bytes = packed.len() as u64;
        if bytes > MAX_TEXTURE_FRAME_BYTES {
            return Err(UploadRejected::RegionTooLarge {
                bytes,
                limit: MAX_TEXTURE_FRAME_BYTES,
            });
        }
        if self.textures.len() >= MAX_TEXTURE_OPERATIONS {
            return Err(UploadRejected::TooManyOperations {
                limit: MAX_TEXTURE_OPERATIONS,
            });
        }
        let total = self.texture_bytes.saturating_add(bytes);
        if total > MAX_TEXTURE_FRAME_BYTES {
            return Err(UploadRejected::FrameBudget {
                bytes: total,
                limit: MAX_TEXTURE_FRAME_BYTES,
            });
        }
        let start = align_up(self.arena.len() as u64) as usize;
        if start > self.arena.len() {
            self.arena.resize(start, 0);
        }
        self.arena.extend_from_slice(packed);
        self.textures.push(TextureOperation {
            target: TextureTarget {
                texture: texture.clone(),
                origin,
            },
            start,
            len: packed.len(),
            width: extent.width,
            height: extent.height,
            texel_bytes,
            pitch,
        });
        self.texture_bytes = total;
        self.writes += 1;
        Ok(())
    }

    /// Packed texture bytes staged for the current transaction.
    #[cfg(any(
        feature = "gpu-image",
        feature = "gpu-text",
        all(feature = "gpu", feature = "text")
    ))]
    pub(crate) fn texture_byte_count(&self) -> u64 {
        self.texture_bytes
    }

    /// Texture operations recorded for the current transaction.
    #[cfg(any(
        feature = "gpu-image",
        feature = "gpu-text",
        all(feature = "gpu", feature = "text")
    ))]
    pub(crate) fn texture_op_count(&self) -> u64 {
        self.textures.len() as u64
    }

    /// Number of `copy_buffer_to_buffer` commands encoded for the current
    /// transaction.
    ///
    /// A staged flush encodes one copy per recorded span. A direct fallback
    /// uses `Queue::write_buffer` and therefore encodes none, which is why the
    /// count is observed here instead of derived from the write count.
    /// Bytes the recorded spans would copy if this frame flushed now.
    ///
    /// This is the flush cost: the requested payload plus every owned byte a
    /// merge pulled in between two dirty windows. A span without a target is
    /// a device-free test span and contributes nothing. Texture payloads are
    /// counted separately by [`Self::texture_byte_count`], so a caller can
    /// still tell matrix movement from buffer movement.
    pub(crate) fn recorded_bytes(&self) -> u64 {
        self.spans
            .iter()
            .filter(|span| span.target.is_some() && !span.dropped)
            .map(|span| span.len as u64)
            .fold(0_u64, u64::saturating_add)
    }

    /// `copy_buffer_to_buffer` commands this frame will encode.
    ///
    /// The flush encodes one copy per recorded span, so the count is known as
    /// soon as the request loop ends: it is the number of spans that carry a
    /// target. Reading the counter the flush increments would report zero
    /// before the encoder runs, which is exactly when prepare asks.
    pub(crate) fn copy_count(&self) -> u64 {
        self.spans
            .iter()
            .filter(|span| span.target.is_some() && !span.dropped)
            .count() as u64
    }

    /// `copy_buffer_to_texture` commands this frame will encode.
    ///
    /// Known before the encoder runs, for the same reason as
    /// [`Self::copy_count`]. Texture copies are reported apart from buffer
    /// copies so "zero buffer copies" cannot be read as "zero uploads".
    #[cfg(any(
        feature = "gpu-image",
        feature = "gpu-text",
        all(feature = "gpu", feature = "text")
    ))]
    pub(crate) fn texture_copy_count(&self) -> u64 {
        self.textures.len() as u64
    }

    /// Whether the frame recorded any upload at all.
    pub(super) fn has_uploads(&self) -> bool {
        !self.spans.is_empty() || !self.textures.is_empty()
    }

    /// Bytes the staging slot has to carry for this frame.
    ///
    /// Buffer copies read the packed arena directly. Texture copies need an
    /// aligned layout, so their payload is laid out after the arena with one
    /// 256-byte row pitch each. The slot reserves the sum.
    fn staged_len(&self) -> u64 {
        let mut used = align_up(self.arena.len() as u64);
        for texture in &self.textures {
            used = used.saturating_add(texture.pitch.saturating_mul(u64::from(texture.height)));
            used = align_up(used);
        }
        used
    }

    /// Encode this transaction's copies into the caller encoder and hand the
    /// staging slot to the submission for recycling.
    ///
    /// A token that does not own the open transaction is ignored, as is a
    /// repeated flush of the same token. An empty frame reports
    /// [`FlushOutcome::Nothing`] without submitting anything. When no slot can
    /// be acquired or filled, the staged bytes are parked as recovery work and
    /// the outcome says so: the frame's copies are **not** in the encoder, and
    /// a caller must not publish a state that assumes they are. Core itself
    /// never falls back to native writes on the spot.
    pub(crate) fn flush(
        &mut self,
        token: FrameToken,
        encoder: &mut wgpu::CommandEncoder,
    ) -> FlushOutcome {
        if !self.transaction.accepts_open(token) {
            return FlushOutcome::ForeignToken;
        }
        if !self.has_uploads() {
            let _ = self.transaction.mark_flushed(token);
            self.last_flush = FlushOutcome::Nothing;
            return FlushOutcome::Nothing;
        }
        let used = self.staged_len();
        let acquired = {
            #[cfg(all(
                feature = "test-hooks",
                feature = "experimental-depth",
                feature = "text"
            ))]
            {
                if std::mem::take(&mut self.refuse_next_flush) {
                    None
                } else {
                    self.acquire(used)
                }
            }
            #[cfg(not(all(
                feature = "test-hooks",
                feature = "experimental-depth",
                feature = "text"
            )))]
            {
                self.acquire(used)
            }
        };
        let outcome = match acquired {
            Some(id) => {
                if self.encode_slot(id, used, encoder) {
                    self.flushed_slot = Some(id);
                    FlushOutcome::Encoded
                } else {
                    self.park_recovery();
                    FlushOutcome::Parked(FlushBlock::SlotUnfillable)
                }
            }
            None => {
                self.park_recovery();
                FlushOutcome::Parked(FlushBlock::NoSlot {
                    bytes: used,
                    budget: self.pool_budget(),
                })
            }
        };
        self.last_flush = outcome;
        let _ = self.transaction.mark_flushed(token);
        outcome
    }

    /// The caller dropped the encoder without submitting it.
    ///
    /// A direct `write_buffer` would still have made the bytes visible on the
    /// next submit, so the staged spans are parked as recovery work for the
    /// backend instead of being discarded; no published data revision may
    /// point at bytes the GPU has not received. Only the transaction that
    /// owns `token` is aborted; a late abort of an older frame leaves the
    /// current arena and pool alone, and repeating the abort is a no-op.
    pub(crate) fn abort_frame(&mut self, token: FrameToken) {
        if !self.transaction.accepts(token) {
            return;
        }
        if self.flushed_slot.is_some() || self.has_uploads() {
            self.park_recovery();
        }
        self.transaction.close(token);
        self.reset();
    }

    /// The caller submitted the encoder carrying this transaction.
    ///
    /// A mismatched token, including a repeated confirmation of an already
    /// closed frame, changes nothing.
    pub(crate) fn commit(&mut self, token: FrameToken) {
        if !self.transaction.accepts(token) {
            return;
        }
        debug_assert!(
            !self.transaction.is_open() || self.arena.is_empty(),
            "commit_compute without encode_compute_tracked"
        );
        if !self.transaction.close(token) {
            return;
        }
        self.reset();
    }

    #[cfg(test)]
    pub(crate) fn token(&self) -> Option<FrameToken> {
        self.transaction.token()
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> UploadState {
        UploadState {
            token: self.transaction.token().map(FrameToken::raw),
            budget: self.budget(),
        }
    }

    #[cfg(test)]
    pub(crate) fn budget(&self) -> UploadBudget {
        let mut budget = UploadBudget {
            slots: self.slots.len(),
            total_capacity: self.slots.iter().map(|slot| slot.capacity).sum(),
            free: 0,
            submitted: 0,
            lost: 0,
            reissues: self.stats.reissues,
            fallbacks: self.stats.fallbacks,
            evictions: self.stats.evictions,
        };
        for slot in &self.slots {
            match slot.state {
                SlotState::Free => budget.free += 1,
                SlotState::Submitted => budget.submitted += 1,
                SlotState::Lost => budget.lost += 1,
            }
        }
        budget
    }

    /// Device-free snapshot of the staging pool.
    ///
    /// Pool allocation and CPU staging are independent: preparation can stage
    /// bytes before flush allocates the first mapped slot. Never infer physical
    /// slot counts or capacity from the arena's payload length.
    pub(crate) fn pool_budget(&mut self) -> PoolBudget {
        self.drain();
        let staged = self.arena.len() as u64;
        let mut budget = PoolBudget {
            slots: self.slots.len(),
            free: 0,
            submitted: 0,
            lost: 0,
            total_capacity: self.slots.iter().map(|slot| slot.capacity).sum(),
            staged_bytes: staged,
        };
        for slot in &self.slots {
            match slot.state {
                SlotState::Free => budget.free += 1,
                SlotState::Submitted => budget.submitted += 1,
                SlotState::Lost => budget.lost += 1,
            }
        }
        budget
    }

    pub(super) fn reset(&mut self) {
        self.arena.clear();
        self.spans.clear();
        self.textures.clear();
        self.texture_bytes = 0;
        self.flushed_slot = None;
        self.writes = 0;
        self.copies = 0;
    }
}
