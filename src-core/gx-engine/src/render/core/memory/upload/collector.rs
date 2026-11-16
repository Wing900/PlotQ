//! Frame upload collection and transaction-facing operations.

use super::*;

impl FrameUploads {
    pub(crate) fn new() -> Self {
        let (returned, recycled) = mpsc::channel();
        Self {
            arena: Vec::new(),
            spans: Vec::new(),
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
            #[cfg(test)]
            stats: UploadCounters::default(),
        }
    }

    /// Open the transaction for `token` and hold its device until it is
    /// flushed or closed. Leftover staged bytes from the previous transaction
    /// are parked as recovery work for the backend to claim through
    /// [`Self::take_recovery`]; this call never submits.
    pub(crate) fn begin_frame(&mut self, token: FrameToken, device: &wgpu::Device) {
        if self.flushed_slot.is_some() || !self.spans.is_empty() {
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
        let payload = self.is_tracing().then(|| bytes.to_vec());
        let span = Span {
            target: Some(target.clone()),
            offset,
            start,
            len: bytes.len(),
            source,
            payload,
            dropped: false,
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
    /// a device-free test span and contributes nothing.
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

    /// Encode this transaction's copies into the caller encoder and hand the
    /// staging slot to the submission for recycling.
    ///
    /// A token that does not own the open transaction is ignored, as is a
    /// repeated flush of the same token. An empty frame marks the transaction
    /// flushed without submitting anything. When no slot can be acquired or
    /// filled, the staged bytes are parked as recovery work instead: Core
    /// itself never falls back to native writes on the spot.
    pub(crate) fn flush(&mut self, token: FrameToken, encoder: &mut wgpu::CommandEncoder) {
        if !self.transaction.accepts_open(token) {
            return;
        }
        if self.spans.is_empty() {
            let _ = self.transaction.mark_flushed(token);
            return;
        }
        let used = align_up(self.arena.len() as u64);
        match self.acquire(used) {
            Some(id) => {
                if self.encode_slot(id, used, encoder) {
                    self.flushed_slot = Some(id);
                } else {
                    self.park_recovery();
                }
            }
            None => self.park_recovery(),
        }
        let _ = self.transaction.mark_flushed(token);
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
        if self.flushed_slot.is_some() || !self.spans.is_empty() {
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
            total_capacity: self.total_capacity(),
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

    pub(super) fn reset(&mut self) {
        self.arena.clear();
        self.spans.clear();
        self.flushed_slot = None;
        self.writes = 0;
        self.copies = 0;
    }
}
