//! Frame-scoped resource uploads.
//!
//! One frame of line, dash and curve preparation issues tens of small
//! `Queue::write_buffer` calls. wgpu turns each of those into a temporary
//! staging buffer plus a transfer command, so the cost tracks call count far
//! more than byte count. This module collects the writes of one frame, copies
//! them once out of a reusable mapped staging slot, and encodes one
//! `copy_buffer_to_buffer` per write into the command buffer the frame already
//! submits.
//!
//! Ownership is explicit: [`FrameUploads`] belongs to a primitive's renderer
//! (today the stroke route's `LineRenderer`), opens and closes with a frame,
//! and borrows the device only for that frame. Resource modules keep deciding
//! *whether* a write is needed; this module only decides where the bytes come
//! from.
//!
//! # Transaction identity
//!
//! Every frame opens one transaction identified by the plan's
//! [`FrameToken`]. `begin`, `flush`, `commit` and `abort_frame` take the token
//! and only act on the transaction it names. A late `commit_compute` for an
//! older plan therefore leaves the current frame's arena, spans and staging
//! slot untouched. Repeated confirmations are no-ops. The token is the plan's
//! generation id, recorded when the transaction opened, so a `remove_line`,
//! `remove_path`, `clear` or target change that advances the renderer's current
//! generation cannot mis-address an already opened transaction.
//!
//! # Staging pool budget
//!
//! Slots are bounded by count (`MAX_SLOTS`) and by capacity
//! (`MAX_TOTAL_BYTES`), and both budgets count `Lost` slots. A slot that was
//! handed to an abandoned or failed submission is marked `Lost` and retained
//! until its completion callback confirms it or it becomes the oldest eviction
//! candidate. It is never mapped or overwritten while a submission may still
//! read it. Eviction drops this module's buffer reference; an in-flight command
//! buffer keeps its own reference until its fence completes, so dropping the
//! record is not a claim that physical memory is reclaimed immediately.
//!
//! Callback identity is the slot id plus its hand-off generation. A stale
//! callback cannot modify a slot that was evicted or reused, because slot ids
//! are never reused and every hand-off increments the generation.
//!
//! # Recovery
//!
//! Core never submits. `begin_frame`, `abort_frame` and a `flush` that
//! could not acquire or fill a slot park leftover staged bytes as recovery
//! work instead of dropping or re-issuing them:
//! [`FrameUploads::take_recovery`] hands that work to the backend frame
//! coordinator, which completes it through one named recovery submit in
//! `backends::upload_recovery`, or, when no staging slot could be acquired,
//! through the same native `Queue::write_buffer` fallback, in span order,
//! at a time it controls. Submitting stays a backend decision: nothing in
//! this module calls `queue.submit`.

use std::sync::mpsc;

mod budget;
mod transaction;

use budget::{Room, SlotMeta, SlotState, make_room};
pub(crate) use transaction::FrameToken;
use transaction::Transaction;

/// Offsets and sizes of `copy_buffer_to_buffer` must be a multiple of this.
pub(crate) const COPY_ALIGN: u64 = 4;
/// Smallest staging slot. The measured workloads need under 1 KiB.
pub(crate) const MIN_SLOT_BYTES: u64 = 64 * 1024;
/// Largest single staging slot. Bigger frames fall back to native writes
/// instead of pinning a large mapped buffer.
pub(crate) const MAX_SLOT_BYTES: u64 = 8 * 1024 * 1024;
/// Capacity budget for the whole pool, including `Lost` slots.
pub(crate) const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
/// Upper bound on slot records in every state. In steady state one exists.
pub(crate) const MAX_SLOTS: usize = 8;

/// One staging slot and the identity of its most recent hand-off.
struct Slot {
    /// Stable across `Vec` reordering and never reused.
    id: u64,
    /// Incremented for every submission that reads this slot. Callbacks from
    /// an earlier hand-off carry the earlier value and are ignored.
    generation: u64,
    buffer: wgpu::Buffer,
    capacity: u64,
    state: SlotState,
    mapped: bool,
}

/// One resource upload held for the current frame.
struct Span {
    /// Target buffer, or `None` for a span a test built without a device.
    target: Option<wgpu::Buffer>,
    offset: u64,
    start: usize,
    len: usize,
    /// Which preparation step produced the bytes.
    source: UploadSource,
    /// Bytes as they are staged, kept only while a trace is recording.
    payload: Option<Vec<u8>>,
    /// Set when the frame decided not to consume this write.
    ///
    /// A dropped span keeps its slot in the list so the staging arena does not
    /// have to be rebuilt and every surviving span keeps its recorded start.
    /// The flush and the counters skip it.
    dropped: bool,
}

/// Preparation step that produced one upload.
///
/// The trace records this so a reader can tell a per-line uniform from a shared
/// arena point run without guessing from the target buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadSource {
    /// A per-line uniform.
    Uniform,
    /// Points of one line inside the shared arena.
    ArenaPoints,
    /// Run ids of one line inside the shared arena.
    ArenaRunIds,
    /// Points of one line in its own buffer.
    LinePoints,
    /// Run ids of one line in its own buffer.
    LineRunIds,
    /// Instance descriptors of the instanced short-line slice.
    InstanceDescriptors,
    /// Dash or curve preparation.
    Compute,
    /// Anything recorded without a declared source.
    Other,
}

/// One recorded upload write, with the identity a replay needs.
///
/// The fields describe the write as the frame issued it: which buffer, at which
/// offset, how many bytes, and where the bytes came from. `target_id` is stable
/// within one capture, not across captures. IDs own buffer handles only while
/// recording. Generation zero means no producer generation was provided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadTraceEntry {
    /// Write order inside the frame, starting at zero.
    pub sequence: u64,
    /// Stable identity of the target buffer.
    pub target_id: u64,
    /// Producer generation, or zero when unavailable; use capture-local identity.
    pub generation: u64,
    /// Byte offset inside the target buffer.
    pub offset: u64,
    /// Bytes written.
    pub len: u64,
    /// Allocated capacity of the target buffer.
    pub capacity: u64,
    /// Which preparation step produced the bytes.
    pub source: UploadSource,
    /// The staged bytes, for a byte-exact replay.
    pub payload: Vec<u8>,
}

/// Callback payload: which hand-off finished and whether its remap succeeded.
type SlotReturn = (u64, u64, bool);

/// Recovery work for one abandoned or leftover upload transaction.
///
/// `begin_frame` and `abort_frame` leave the frame's staged bytes here instead
/// of submitting them; the backend frame coordinator takes the work with
/// [`FrameUploads::take_recovery`] and owns whether it is encoded into the
/// next frame encoder or submitted on its own. Core never submits.
///
/// The batch borrows nothing from `FrameUploads`: the staged bytes move into
/// the work item, so the collector may open the next transaction immediately.
#[derive(Debug)]
pub(crate) struct UploadRecovery {
    /// The whole staged arena of the closed transaction.
    bytes: Vec<u8>,
    /// Target-owning live spans in original write order.
    copies: Vec<RecoveryOwner>,
    /// Staging slot the submit may hand to the queue, when one was acquired.
    slot: Option<u64>,
}

/// One live recovery span, owning its target buffer.
#[derive(Debug)]
struct RecoveryOwner {
    target: wgpu::Buffer,
    offset: u64,
    start: usize,
    len: usize,
}

impl UploadRecovery {
    /// Whether there is no live copy to recover.
    pub(crate) fn is_empty(&self) -> bool {
        self.copies.is_empty()
    }

    /// Issue every copy as a native `Queue::write_buffer`, in span order.
    ///
    /// This is the fallback the historical re-issue used when no staging slot
    /// could be acquired. The span order is preserved. The backend decides
    /// when this runs; nothing here submits.
    pub(crate) fn write_direct(&self, queue: &wgpu::Queue) {
        for copy in &self.copies {
            queue.write_buffer(
                &copy.target,
                copy.offset,
                &self.bytes[copy.start..copy.start + copy.len],
            );
        }
    }

    /// Encode one `copy_buffer_to_buffer` per live span into `encoder`,
    /// reading from the passed staging buffer.
    ///
    /// Returns `false` when this recovery carries no staged slot buffer, so
    /// the caller can fall back to [`Self::write_direct`].
    #[allow(dead_code)]
    pub(crate) fn encode_into(
        &self,
        staging: &wgpu::Buffer,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        if self.slot.is_none() {
            return false;
        }
        for copy in &self.copies {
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
}

/// Frame-scoped upload collector with a reusable mapped staging pool.
pub(crate) struct FrameUploads {
    arena: Vec<u8>,
    spans: Vec<Span>,
    slots: Vec<Slot>,
    next_slot: u64,
    transaction: Transaction,
    returned: mpsc::Sender<SlotReturn>,
    recycled: mpsc::Receiver<SlotReturn>,
    device: Option<wgpu::Device>,
    flushed_slot: Option<u64>,
    /// Leftover work from the transaction `begin_frame`, `abort_frame` or a
    /// failed `flush` closed, waiting for the backend to claim it with
    /// [`Self::take_recovery`].
    pending: Option<UploadRecovery>,
    /// Non-empty upload writes recorded for the current transaction.
    writes: u64,
    /// Recorded writes of the current frame, when tracing is on.
    trace: Option<Vec<UploadTraceEntry>>,
    /// Stable ids of traced buffers, keyed by buffer identity.
    trace_ids: Vec<(wgpu::Buffer, u64)>,
    /// Next stable buffer id.
    next_trace_id: u64,
    /// `copy_buffer_to_buffer` commands encoded for the current transaction.
    copies: u64,
    #[cfg(test)]
    stats: UploadCounters,
}

/// Test-only pool counters used by the resource-bound regressions.
#[cfg(test)]
#[derive(Debug, Default, Clone, Copy)]
struct UploadCounters {
    reissues: u64,
    fallbacks: u64,
    evictions: u64,
}

/// Snapshot of the staging pool, for targeted tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UploadBudget {
    pub(crate) slots: usize,
    pub(crate) total_capacity: u64,
    pub(crate) free: usize,
    pub(crate) submitted: usize,
    pub(crate) lost: usize,
    pub(crate) reissues: u64,
    pub(crate) fallbacks: u64,
    pub(crate) evictions: u64,
}

/// Open transaction token plus pool budget, for targeted tests.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UploadState {
    pub(crate) token: Option<u64>,
    pub(crate) budget: UploadBudget,
}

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

    /// Start recording this frame's upload writes.
    ///
    /// Recording copies each write's bytes, so it is meant for a measurement
    /// frame that is timed separately from the frames used for the p50/p95
    /// figure. Nothing is read back from the GPU.
    pub(crate) fn begin_trace(&mut self) {
        self.trace_ids.clear();
        self.next_trace_id = 1;
        self.trace = Some(Vec::new());
    }

    /// Stop recording and return the writes of the frame just traced.
    pub(crate) fn take_trace(&mut self) -> Option<Vec<UploadTraceEntry>> {
        let trace = self.trace.take();
        self.trace_ids.clear();
        for span in &mut self.spans {
            span.payload = None;
        }
        trace
    }

    /// Whether detailed upload diagnostics are enabled for this capture.
    pub(crate) fn is_tracing(&self) -> bool {
        self.trace.is_some()
    }

    /// Stable identity of one buffer, assigned on first sight.
    ///
    /// Identity is the buffer's own handle, so a buffer that was dropped and
    /// reallocated gets a new id even when it reuses the same size.
    fn trace_id(&mut self, buffer: &wgpu::Buffer) -> u64 {
        if let Some((_, id)) = self.trace_ids.iter().find(|(known, _)| known == buffer) {
            return *id;
        }
        let id = self.next_trace_id;
        self.next_trace_id = self.next_trace_id.wrapping_add(1);
        self.trace_ids.push((buffer.clone(), id));
        id
    }

    /// Record one write into the trace, when a trace is running.
    ///
    /// Called from the staging path, so the recorded order is the order the
    /// frame issued its writes.
    fn note_trace(&mut self, span: &Span) {
        let Some(payload) = span.payload.clone() else {
            return;
        };
        if self.trace.is_none() {
            return;
        }
        let Some(target) = span.target.as_ref() else {
            return;
        };
        let target_id = self.trace_id(target);
        let Some(trace) = self.trace.as_mut() else {
            return;
        };
        let sequence = trace.len() as u64;
        trace.push(UploadTraceEntry {
            sequence,
            target_id,
            generation: 0,
            offset: span.offset,
            len: span.len as u64,
            capacity: target.size(),
            source: span.source,
            payload,
        });
    }

    /// Record one write into the trace without a GPU buffer.
    ///
    /// Test-only: the real path derives the buffer identity from the target,
    /// which a device-free test cannot construct.
    #[cfg(test)]
    fn note_trace_parts(
        &mut self,
        target_id: u64,
        offset: u64,
        len: u64,
        source: UploadSource,
        payload: Vec<u8>,
    ) {
        let Some(trace) = self.trace.as_mut() else {
            return;
        };
        let sequence = trace.len() as u64;
        trace.push(UploadTraceEntry {
            sequence,
            target_id,
            generation: 0,
            offset,
            len,
            capacity: 0,
            source,
            payload,
        });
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

    /// Park the current staged bytes as recovery work for the backend.
    ///
    /// Called by `begin_frame`, `abort_frame` and a failed `flush` when the
    /// previous transaction left unsubmitted work behind. The staging state
    /// that a recovery submit needs (a free slot, or the knowledge that none
    /// can be acquired, in which case the recovery falls back to native
    /// writes) is captured here; nothing is encoded or submitted by this
    /// call.
    ///
    /// An earlier parked recovery that was never claimed is folded into the
    /// new work item: its bytes are prepended and its span start offsets are
    /// shifted, so one recovery submit delivers both transactions in the
    /// original write order. The older work item's slot, when it had one,
    /// is left for the pool to recycle and cannot leak: the collector still
    /// owns the record and the slot is never remapped while a submission may
    /// read it.
    fn park_recovery(&mut self) {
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
        let used = align_up(bytes.len() as u64);
        let slot = self.acquire(used);
        #[cfg(test)]
        if slot.is_none() {
            self.stats.fallbacks += 1;
        }
        self.pending = Some(UploadRecovery { bytes, copies, slot });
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
    /// slot or the slot cannot be filled, so the caller can fall back to
    /// [`UploadRecovery::write_direct`]. Nothing here submits: the backend
    /// owns the submit that carries this encoder.
    pub(crate) fn stage_recovery(
        &mut self,
        work: &UploadRecovery,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        let Some(id) = work.slot else {
            return false;
        };
        if !self.submit_slot(id, encoder, work.bytes.len() as u64, &work.bytes) {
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
        if slot.mapped {
            let Ok(mut view) = slot.buffer.slice(..).get_mapped_range_mut() else {
                slot.mapped = false;
                slot.state = SlotState::Lost;
                return false;
            };
            view.slice(0..arena_len as usize).copy_from_slice(bytes);
            drop(view);
            slot.buffer.unmap();
            slot.mapped = false;
        }
        let generation = slot.generation.wrapping_add(1);
        slot.generation = generation;
        let sender = self.returned.clone();
        encoder.map_buffer_on_submit(&slot.buffer, wgpu::MapMode::Write, .., move |result| {
            let _ = sender.send((id, generation, result.is_ok()));
        });
        slot.state = SlotState::Submitted;
        true
    }

    fn reset(&mut self) {
        self.arena.clear();
        self.spans.clear();
        self.flushed_slot = None;
        self.writes = 0;
        self.copies = 0;
    }

    #[cfg(test)]
    fn total_capacity(&self) -> u64 {
        self.slots.iter().map(|slot| slot.capacity).sum()
    }

    fn drain(&mut self) {
        while let Ok((id, generation, mapped)) = self.recycled.try_recv() {
            let Some(slot) = self
                .slots
                .iter_mut()
                .find(|slot| slot.id == id && slot.generation == generation)
            else {
                continue;
            };
            if slot.state == SlotState::Free {
                // A free slot has no outstanding hand-off. Ignoring a
                // duplicate return keeps its mapped flag truthful.
                continue;
            }
            slot.mapped = mapped;
            slot.state = match (slot.state, mapped) {
                (SlotState::Submitted | SlotState::Lost, true) => SlotState::Free,
                (SlotState::Submitted, false) => SlotState::Lost,
                (state, _) => state,
            };
        }
    }

    /// Find or create a slot for `used` bytes.
    ///
    /// Slot records stay within `MAX_SLOTS` and the pool stays within
    /// `MAX_TOTAL_BYTES`. Both budgets count lost slots. When only submitted
    /// slots remain, the caller falls back to native writes instead of waiting.
    fn acquire(&mut self, used: u64) -> Option<u64> {
        self.drain();
        if used > MAX_SLOT_BYTES {
            return None;
        }
        if let Some(slot) = self
            .slots
            .iter()
            .find(|slot| slot.state == SlotState::Free && slot.capacity >= used)
        {
            return Some(slot.id);
        }
        let capacity = used
            .max(COPY_ALIGN)
            .next_power_of_two()
            .clamp(MIN_SLOT_BYTES, MAX_SLOT_BYTES);
        loop {
            let metas: Vec<SlotMeta> = self
                .slots
                .iter()
                .map(|slot| SlotMeta {
                    id: slot.id,
                    capacity: slot.capacity,
                    state: slot.state,
                })
                .collect();
            match make_room(&metas, capacity) {
                Room::Ready => break,
                Room::Evict(index) => self.evict(index),
                Room::Full => return None,
            }
        }
        let device = self.device.as_ref()?;
        let id = self.next_slot;
        self.next_slot = self.next_slot.wrapping_add(1);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX frame upload staging"),
            size: capacity,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        self.slots.push(Slot {
            id,
            generation: 0,
            buffer,
            capacity,
            state: SlotState::Free,
            mapped: true,
        });
        Some(id)
    }

    fn evict(&mut self, index: usize) {
        let slot = self.slots.swap_remove(index);
        if slot.mapped {
            slot.buffer.unmap();
        }
        #[cfg(test)]
        {
            self.stats.evictions += 1;
        }
        // Only this module's reference is released. A submission that already
        // reads the buffer keeps it alive until its fence completes, and its
        // late callback is ignored because the id is gone.
        drop(slot);
    }

    /// Write the arena into a free slot and encode the copies. Returns false
    /// when the slot is not in the mapped state we expect, so the caller can
    /// fall back to native writes instead of dropping the upload.
    fn encode_slot(&mut self, id: u64, used: u64, encoder: &mut wgpu::CommandEncoder) -> bool {
        let Some(index) = self.slots.iter().position(|slot| slot.id == id) else {
            return false;
        };
        let (buffer, capacity, generation) = {
            let slot = &self.slots[index];
            (
                slot.buffer.clone(),
                slot.capacity,
                slot.generation.wrapping_add(1),
            )
        };
        if capacity < used {
            return false;
        }
        let Ok(mut view) = buffer.slice(..).get_mapped_range_mut() else {
            let slot = &mut self.slots[index];
            slot.mapped = false;
            slot.state = SlotState::Lost;
            return false;
        };
        view.slice(0..self.arena.len()).copy_from_slice(&self.arena);
        drop(view);
        buffer.unmap();
        {
            let slot = &mut self.slots[index];
            slot.mapped = false;
            slot.generation = generation;
        }
        for span in &self.spans {
            let Some(target) = span.target.as_ref() else {
                continue;
            };
            if span.dropped {
                continue;
            }
            encoder.copy_buffer_to_buffer(
                &buffer,
                span.start as u64,
                target,
                span.offset,
                span.len as u64,
            );
            self.copies += 1;
        }
        let sender = self.returned.clone();
        encoder.map_buffer_on_submit(&buffer, wgpu::MapMode::Write, .., move |result| {
            let _ = sender.send((id, generation, result.is_ok()));
        });
        self.slots[index].state = SlotState::Submitted;
        true
    }
}

impl Drop for FrameUploads {
    fn drop(&mut self) {
        // A mapped buffer must not outlive the device that owns it. Unmapping
        // an already unmapped buffer is a validation error, so the state is
        // tracked with the slot.
        for slot in &self.slots {
            if slot.mapped {
                slot.buffer.unmap();
            }
        }
    }
}

fn align_up(value: u64) -> u64 {
    value.div_ceil(COPY_ALIGN) * COPY_ALIGN
}

#[cfg(test)]
mod tests;
