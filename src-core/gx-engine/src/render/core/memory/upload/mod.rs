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
mod collector;
mod pool;
mod recovery;
mod trace;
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

fn align_up(value: u64) -> u64 {
    value.div_ceil(COPY_ALIGN) * COPY_ALIGN
}

#[cfg(test)]
mod tests;
