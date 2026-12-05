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
/// `copy_buffer_to_texture` requires every row to start on this boundary.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
pub(crate) const COPY_BYTES_PER_ROW_ALIGNMENT: u64 = 256;
/// Largest packed texture payload one frame may stage.
///
/// The staging pool cannot hold a single 4096^2 `R32Float` image (64 MiB), so
/// texture traffic gets its own per-frame ceiling instead of an enlarged pool
/// budget. A frame above this limit is rejected, never silently downgraded.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
pub(crate) const MAX_TEXTURE_FRAME_BYTES: u64 = 32 * 1024 * 1024;
/// Largest number of texture operations one frame may record.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
pub(crate) const MAX_TEXTURE_OPERATIONS: usize = 64;

/// Why a texture operation was not recorded.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UploadRejected {
    /// The operation alone exceeds [`MAX_TEXTURE_FRAME_BYTES`].
    RegionTooLarge { bytes: u64, limit: u64 },
    /// The frame's staged texture bytes would exceed [`MAX_TEXTURE_FRAME_BYTES`].
    FrameBudget { bytes: u64, limit: u64 },
    /// The frame already recorded [`MAX_TEXTURE_OPERATIONS`] operations.
    TooManyOperations { limit: usize },
    /// A row is wider than the 256-byte-aligned pitch can express.
    RowTooWide { width: u32, texel_bytes: u32 },
}

/// Row pitch a `copy_buffer_to_texture` of `width` texels needs.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
pub(crate) fn texture_row_pitch(width: u32, texel_bytes: u32) -> Option<u64> {
    let raw = u64::from(width).checked_mul(u64::from(texel_bytes))?;
    if raw == 0 || raw > u64::from(u32::MAX) {
        return None;
    }
    Some(raw.div_ceil(COPY_BYTES_PER_ROW_ALIGNMENT) * COPY_BYTES_PER_ROW_ALIGNMENT)
}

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
    /// Resident revisions survive abort through recovery; frame-local camera
    /// and sorting writes are discarded when their frame is not submitted.
    recover: bool,
}

/// Refusal to stage a write that must never escape a cancelled frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg(all(feature = "experimental-depth", feature = "text"))]
pub(crate) enum FrameWriteError {
    /// The caller does not own an open transaction.
    ForeignToken,
    /// The shared frame cannot fit a single staging slot.
    Budget,
}

/// The destination of one texture operation.
///
/// The texture handle keeps the resource alive for as long as the operation is
/// recorded, which is what lets an aborted frame park the copy without the
/// caller holding the texture.
#[derive(Debug, Clone)]
struct TextureTarget {
    texture: wgpu::Texture,
    origin: wgpu::Origin3d,
}

/// One staged texture region: packed rows inside the frame arena plus the
/// destination sub-rectangle.
///
/// `start`/`len` describe the packed payload in the arena. `pitch` is the
/// 256-byte-aligned row stride the flush lays the payload out with, so
/// `staging_len` is what the slot actually has to carry.
#[derive(Debug, Clone)]
struct TextureOperation {
    target: TextureTarget,
    start: usize,
    len: usize,
    width: u32,
    height: u32,
    texel_bytes: u32,
    pitch: u64,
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

/// Why a staged flush could not reach the encoder.
///
/// A parked frame carries its bytes as recovery work and encodes **no** copy
/// into the caller's encoder, so the caller must not publish a device state
/// that assumes those bytes arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlushBlock {
    /// No staging slot could be acquired or filled.
    NoSlot {
        /// Bytes the frame asked the slot to carry.
        bytes: u64,
        /// Pool state at the moment the request failed.
        budget: PoolBudget,
    },
    /// A slot was acquired but its mapped window or size check failed.
    SlotUnfillable,
}

/// What one staged flush did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlushOutcome {
    /// The frame's copies are in the caller's encoder.
    Encoded,
    /// The frame recorded no upload at all; nothing had to be encoded.
    #[default]
    Nothing,
    /// The token did not own an open transaction; nothing was touched.
    ForeignToken,
    /// The frame was parked as recovery work and is **not** in the encoder.
    Parked(FlushBlock),
}

impl FlushOutcome {
    /// Whether this frame's device-visible bytes are in the caller's encoder.
    pub const fn is_encoded(self) -> bool {
        matches!(self, Self::Encoded | Self::Nothing)
    }

    /// Whether the frame is waiting for a recovery submit.
    pub const fn is_parked(self) -> bool {
        matches!(self, Self::Parked(_))
    }
}

/// Device-free snapshot of the staging pool.
///
/// Reported alongside a failed acquisition so a reader can state the real
/// condition instead of guessing from timing.
///
/// `staged_bytes` describes the CPU arena; `total_capacity` sums actual mapped
/// pool buffer capacities. A newly prepared frame can have staged bytes and
/// zero pool slots until flush allocates one. Slot counts always describe the
/// physical records and equal free + submitted + lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolBudget {
    /// Slot records in every state.
    pub slots: usize,
    /// Free slots.
    pub free: usize,
    /// Slots handed to a submission that has not completed.
    pub submitted: usize,
    /// Slots owned by an abandoned or failed submission.
    pub lost: usize,
    /// Total capacity of the pool in bytes.
    pub total_capacity: u64,
    /// Bytes the open transaction has staged into the arena.
    pub staged_bytes: u64,
}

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
    /// Target-owning live texture operations in original write order.
    textures: Vec<TextureRecoveryOwner>,
}

/// One live recovery span, owning its target buffer.
#[derive(Debug)]
struct RecoveryOwner {
    target: wgpu::Buffer,
    offset: u64,
    start: usize,
    len: usize,
}

/// One live recovery texture operation, owning its destination.
///
/// The payload stays in the recovery's arena; `pitch` is the aligned row
/// stride the recovery encodes with, so a parked operation needs no second
/// copy of its bytes.
#[derive(Debug)]
struct TextureRecoveryOwner {
    target: TextureTarget,
    start: usize,
    len: usize,
    width: u32,
    height: u32,
    texel_bytes: u32,
    pitch: u64,
}

impl UploadRecovery {
    /// Whether there is no live copy to recover.
    pub(crate) fn is_empty(&self) -> bool {
        self.copies.is_empty() && self.textures.is_empty()
    }

    /// Issue every copy as a native `Queue::write_buffer` / `Queue::write_texture`,
    /// in span order.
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
        for texture in &self.textures {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture.target.texture,
                    mip_level: 0,
                    origin: texture.target.origin,
                    aspect: wgpu::TextureAspect::All,
                },
                &self.bytes[texture.start..texture.start + texture.len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(texture.width * texture.texel_bytes),
                    rows_per_image: Some(texture.height),
                },
                wgpu::Extent3d {
                    width: texture.width,
                    height: texture.height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Bytes the recovery's staging slot has to carry.
    ///
    /// Buffer copies read the packed arena; texture copies read an aligned
    /// layout, so the slot must reserve the larger of the two.
    fn staged_len(&self) -> u64 {
        let mut used = align_up(self.bytes.len() as u64);
        for texture in &self.textures {
            used = used.saturating_add(texture.pitch.saturating_mul(u64::from(texture.height)));
            used = align_up(used);
        }
        used
    }
}

/// Frame-scoped upload collector with a reusable mapped staging pool.
pub(crate) struct FrameUploads {
    arena: Vec<u8>,
    spans: Vec<Span>,
    /// Texture regions staged this frame, in write order.
    textures: Vec<TextureOperation>,
    /// Packed texture bytes staged this frame.
    texture_bytes: u64,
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
    /// What the most recent flush did.
    last_flush: FlushOutcome,
    #[cfg(all(
        feature = "test-hooks",
        feature = "experimental-depth",
        feature = "text"
    ))]
    refuse_next_flush: bool,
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

/// Largest staging slot the pool will hand out.
///
/// A frame whose staged bytes (packed arena plus padded texture rows) exceed
/// this cannot be flushed through one slot; the collector parks it as recovery
/// work instead. Reported so a caller can state the real threshold rather than
/// guess it.
/// Largest byte count one staging slot may hold.
///
/// A caller that plans a frame's uploads needs this to derive the pool's total
/// capacity (`slots * this`) and to know what single write is too large to
/// ever be staged.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-marker",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
pub const fn max_staging_slot_bytes() -> u64 {
    MAX_SLOT_BYTES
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

/// Lay out one texture region's packed rows into a mapped slot view.
///
/// `arena` holds the packed rows contiguously starting at `start`; each row is
/// `width * texel_bytes` bytes. The destination row begins at `offset` and is
/// padded to `pitch`. Returns the next free aligned offset.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
#[allow(clippy::too_many_arguments)]
fn write_texture_rows(
    view: &mut wgpu::BufferViewMut,
    arena: &[u8],
    start: usize,
    width: u32,
    height: u32,
    texel_bytes: u32,
    offset: u64,
    pitch: u64,
) -> u64 {
    let row = width as usize * texel_bytes as usize;
    let pitch_usize = pitch as usize;
    for y in 0..height as usize {
        let src = start + y * row;
        let dst = offset as usize + y * pitch_usize;
        view.slice(dst..dst + row)
            .copy_from_slice(&arena[src..src + row]);
        if pitch_usize > row {
            view.slice(dst + row..dst + pitch_usize).fill(0);
        }
    }
    align_up(offset.saturating_add(pitch.saturating_mul(u64::from(height))))
}

#[cfg(test)]
mod tests;
