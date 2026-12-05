//! Instance, label-uniform and draw-order buffers for the resident text path.
//!
//! The store says *what changed*; this module says *what bytes to send*. It owns
//! a chunked instance arena, the draw-order table and the dirty-range merge that
//! turns a scatter of one-row edits into a small number of contiguous uploads.
//!
//! # Why chunks instead of a per-label range
//!
//! A label's glyph count changes when its text changes. Growing a contiguous
//! per-label range would move every later label, which turns one edited tick
//! into a full-buffer rewrite. A chunk per label, drawn from a size-classed free
//! list, keeps an edit local: the chunk is reused when its capacity still fits
//! and only then does the label get a new one.
//!
//! # Why a draw-order table
//!
//! Chunks make instance addresses a function of allocation history, not of
//! painter order. The shader therefore reads instances through a
//! `draw_order` index: draw slot `i` samples `instances[draw_order[i]]`. A
//! reorder of existing labels rewrites that table (one `u32` per visible row)
//! and no instance row at all.
//!
//! # Blanking
//!
//! A released or shortened chunk must be overwritten with degenerate instances,
//! because a stale row is still reachable through an old order entry. Both
//! [`InstanceArena::release`] and [`InstanceArena::write`] return the range they
//! blanked so the encoder stages it.
//!
//! # ABI
//!
//! [`GlyphInstance`] and [`LabelUniformGpu`] are `#[repr(C)]` mirrors of the
//! shader structs. The static assertions below fail the build if a field changes
//! size or order, which is cheaper than discovering it as a shifted image.

use crate::render::primitives::text::identity::ClipRect;

/// Bytes of one instance as the shader reads it.
pub const INSTANCE_BYTES: usize = 16;
/// Bytes of one label uniform as the shader reads it.
///
/// `origin`(8) + `sin_cos`(8) + `color`(4) + `visible`(4) + two pads(8) +
/// `clip`(16). The total is a multiple of 16, so an array stride of 48 is valid
/// for a WGSL uniform as well as a storage buffer.
pub const LABEL_UNIFORM_BYTES: usize = 48;
/// Bytes of one draw-order index.
pub const ORDER_BYTES: usize = 4;

/// Smallest chunk an allocation rounds up to, in instances.
pub const MIN_CHUNK: usize = 4;

/// One stable local layout and its versioned family handle.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphInstance {
    /// Local glyph position; screen position lives in the label.
    pub local: [f32; 2],
    /// Low 16 bits: family slot; high 16 bits: generation.
    pub descriptor: u32,
    /// Label slot that owns the transform and clip.
    pub label: u32,
}
impl Default for GlyphInstance {
    fn default() -> Self {
        Self::blank()
    }
}
impl GlyphInstance {
    /// A non-drawing row, used for freed chunks.
    pub fn blank() -> Self {
        Self {
            local: [0.0; 2],
            descriptor: super::descriptor::INVALID_HANDLE,
            label: 0,
        }
    }
    /// Whether this row is explicitly hidden.
    pub fn is_blank(&self) -> bool {
        self.descriptor == super::descriptor::INVALID_HANDLE
    }
    /// Build a row from local layout, versioned descriptor and label.
    pub fn new(local: [f32; 2], descriptor: u32, label: u32) -> Self {
        Self {
            local,
            descriptor,
            label,
        }
    }
}

/// One label transform as uploaded to the GPU.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelUniformGpu {
    /// PlotQ display origin of the label area.
    pub origin: [f32; 2],
    /// `(sin, cos)` of the label rotation; `(0.0, 1.0)` for unrotated text.
    pub sin_cos: [f32; 2],
    /// Packed straight sRGB colour `r | g<<8 | b<<16 | a<<24`.
    pub color: u32,
    /// `1` when visible, `0` when retired.
    pub visible: u32,
    /// Padding to the 16-byte alignment.
    pub _pad0: u32,
    /// Padding to the 16-byte alignment.
    pub _pad1: u32,
    /// PlotQ clip `[left, bottom, right, top]`; open bounds when unclipped.
    pub clip: [f32; 4],
}

impl LabelUniformGpu {
    /// A uniform that draws nothing.
    pub fn hidden() -> Self {
        Self {
            origin: [0.0; 2],
            sin_cos: [0.0, 1.0],
            color: 0,
            visible: 0,
            _pad0: 0,
            _pad1: 0,
            clip: [0.0, 0.0, 0.0, 0.0],
        }
    }

    /// Pack an sRGB byte colour the way the shader unpacks it.
    pub fn pack_color(color: [u8; 4]) -> u32 {
        u32::from(color[0])
            | (u32::from(color[1]) << 8)
            | (u32::from(color[2]) << 16)
            | (u32::from(color[3]) << 24)
    }

    /// Convert a clip rectangle into the shader's `[left, bottom, right, top]`.
    ///
    /// `ClipRect` stores a top edge plus a height in PlotQ space (`+Y` up), so the
    /// bottom is `top - height`. A missing clip becomes open bounds, which the
    /// shader treats as "no clipping" without a branch per fragment. Bounds
    /// remain finite so shader arithmetic never depends on infinity handling.
    pub fn pack_clip(clip: Option<ClipRect>) -> [f32; 4] {
        match clip {
            Some(clip) => [
                clip.left_px as f32,
                (clip.top_px - clip.height_px) as f32,
                (clip.left_px + clip.width_px) as f32,
                clip.top_px as f32,
            ],
            None => [-f32::MAX, -f32::MAX, f32::MAX, f32::MAX],
        }
    }
}

/// Quarter-turn `(sin, cos)` pair the shader rotates by.
///
/// The mask itself is pre-rotated in the atlas (see `rotate_mask`), so the
/// quad's extents and origin already carry the turn. The shader only needs the
/// turn to map a glyph's own baseline-relative offset into label space; using
/// the exact quarter-turn sine and cosine keeps that mapping pixel-exact
/// instead of accumulating float drift from an angle in degrees.
pub const fn quarter_sin_cos(turn: u8) -> [f32; 2] {
    match turn & 3 {
        1 => [1.0, 0.0],
        2 => [0.0, -1.0],
        3 => [-1.0, 0.0],
        _ => [0.0, 1.0],
    }
}

// The shader declares these strides. A silent mismatch would shift every glyph.
const _: () = assert!(std::mem::size_of::<GlyphInstance>() == INSTANCE_BYTES);
const _: () = assert!(std::mem::size_of::<LabelUniformGpu>() == LABEL_UNIFORM_BYTES);
const _: () = assert!(std::mem::align_of::<GlyphInstance>() == 4);
const _: () = assert!(std::mem::align_of::<LabelUniformGpu>() == 4);

/// One label's instance range inside the arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    /// First instance index.
    pub start: usize,
    /// Reserved capacity in instances.
    pub capacity: usize,
    /// Instances currently used.
    pub len: usize,
}

impl Chunk {
    /// Whether the chunk can hold `len` instances without moving.
    pub fn fits(&self, len: usize) -> bool {
        self.capacity >= len
    }
}

/// Failure of an arena operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// The arena would exceed its configured instance capacity.
    ArenaFull {
        /// Instances requested in total.
        required: usize,
        /// Configured capacity.
        capacity: usize,
    },
    /// A chunk index is not a live chunk of this arena.
    InvalidChunk {
        /// First instance index that was addressed.
        start: usize,
    },
    /// The label index exceeds the uniform array.
    LabelOutOfRange {
        /// Label slot that was addressed.
        label: u32,
        /// Configured label capacity.
        capacity: usize,
    },
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ArenaFull { required, capacity } => write!(
                f,
                "instance arena needs {required} instances, capacity is {capacity}"
            ),
            Self::InvalidChunk { start } => write!(f, "no live chunk starts at {start}"),
            Self::LabelOutOfRange { label, capacity } => {
                write!(f, "label slot {label} exceeds capacity {capacity}")
            }
        }
    }
}

impl std::error::Error for EncodeError {}

/// Chunked instance arena.
///
/// The arena owns one `Vec` sized to the maximum instance count at construction
/// and never reallocates. Free chunks are held in a size-classed list and reused,
/// so a label whose glyph count stays inside its capacity keeps its range.
#[derive(Debug)]
pub struct InstanceArena {
    data: Vec<GlyphInstance>,
    free: Vec<Chunk>,
    high_water: usize,
    capacity: usize,
    active: usize,
}

impl InstanceArena {
    /// Create an arena for at most `capacity` instances.
    pub fn new(capacity: usize) -> Self {
        Self {
            data: vec![GlyphInstance::blank(); capacity],
            free: Vec::new(),
            high_water: 0,
            capacity,
            active: 0,
        }
    }

    /// Configured instance capacity.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Highest instance index the arena has ever handed out.
    ///
    /// This is an address bound for the buffer, not the draw count: the draw
    /// covers the live order table, which may be shorter.
    pub fn high_water(&self) -> usize {
        self.high_water
    }

    /// Instances currently used by live labels.
    pub fn active(&self) -> usize {
        self.active
    }

    /// Instances available for reuse in the free list.
    pub fn free_instances(&self) -> usize {
        self.free.iter().map(|chunk| chunk.capacity).sum()
    }

    /// The whole instance array, for a bulk upload.
    pub fn data(&self) -> &[GlyphInstance] {
        &self.data
    }

    /// One instance by index.
    pub fn instance(&self, index: usize) -> Option<&GlyphInstance> {
        self.data.get(index)
    }

    /// Reserve a chunk of at least `len` instances.
    ///
    /// A free chunk of sufficient capacity is reused as-is rather than split,
    /// which keeps ownership simple and bounds the number of chunks by
    /// [`Self::capacity`].
    ///
    /// # Errors
    ///
    /// [`EncodeError::ArenaFull`] when neither the free list nor the tail can
    /// serve the request.
    pub fn allocate(&mut self, len: usize) -> Result<Chunk, EncodeError> {
        let wanted = len.max(MIN_CHUNK).next_power_of_two();
        if let Some(index) = self.free.iter().position(|chunk| chunk.capacity >= wanted) {
            let mut chunk = self.free.swap_remove(index);
            chunk.len = len;
            self.active += len;
            return Ok(chunk);
        }
        let start = self.high_water;
        let end = start.checked_add(wanted).ok_or(EncodeError::ArenaFull {
            required: start.saturating_add(wanted),
            capacity: self.capacity,
        })?;
        if end > self.capacity {
            return Err(EncodeError::ArenaFull {
                required: end,
                capacity: self.capacity,
            });
        }
        self.high_water = end;
        self.active += len;
        Ok(Chunk {
            start,
            capacity: wanted,
            len,
        })
    }

    /// Write a label's glyphs into its chunk and blank the tail.
    ///
    /// Returns the inclusive-exclusive range that must be staged: the new
    /// glyphs plus any instances the previous, longer version left behind.
    ///
    /// # Errors
    ///
    /// [`EncodeError::InvalidChunk`] when `chunk` does not name a live range or
    /// `instances` does not fit.
    pub fn write(
        &mut self,
        chunk: &mut Chunk,
        instances: &[GlyphInstance],
        previous_len: usize,
    ) -> Result<std::ops::Range<usize>, EncodeError> {
        if chunk.start + chunk.capacity > self.high_water {
            return Err(EncodeError::InvalidChunk { start: chunk.start });
        }
        if instances.len() > chunk.capacity {
            return Err(EncodeError::InvalidChunk { start: chunk.start });
        }
        self.active = self.active.saturating_sub(chunk.len);
        chunk.len = instances.len();
        self.active += chunk.len;

        let start = chunk.start;
        self.data[start..start + instances.len()].copy_from_slice(instances);
        let blank_end = previous_len.min(chunk.capacity).max(instances.len());
        for slot in &mut self.data[start + instances.len()..start + blank_end] {
            *slot = GlyphInstance::blank();
        }
        Ok(start..start + blank_end)
    }

    /// Rewrite exactly one instance.
    ///
    /// This is the path a bucket change takes: the label keeps its chunk and only
    /// the moved glyph is written.
    ///
    /// # Errors
    ///
    /// [`EncodeError::InvalidChunk`] when the index is beyond the high water.
    pub fn write_one(&mut self, index: usize, instance: GlyphInstance) -> Result<(), EncodeError> {
        if index >= self.high_water {
            return Err(EncodeError::InvalidChunk { start: index });
        }
        self.data[index] = instance;
        Ok(())
    }

    /// Read one instance row for comparison, or `None` past the high water.
    pub fn row(&self, index: usize) -> Option<&GlyphInstance> {
        (index < self.high_water).then(|| &self.data[index])
    }

    /// Blank rows `start..end` without releasing the chunk.
    ///
    /// A shortened label keeps its capacity and blanks its old tail, so a later
    /// growth reuses the same address.
    ///
    /// # Errors
    ///
    /// [`EncodeError::InvalidChunk`] when the range runs past the high water.
    pub fn blank(
        &mut self,
        start: usize,
        end: usize,
    ) -> Result<std::ops::Range<usize>, EncodeError> {
        let end = end.min(self.high_water);
        if start > end {
            return Err(EncodeError::InvalidChunk { start });
        }
        for slot in &mut self.data[start..end] {
            *slot = GlyphInstance::blank();
        }
        Ok(start..end)
    }

    /// Release a chunk and blank its instances.
    ///
    /// Returns the range that must be staged: a released range is still
    /// reachable through a stale order entry, so it has to be blanked.
    ///
    /// # Errors
    ///
    /// [`EncodeError::InvalidChunk`] when `chunk` does not name a live range.
    pub fn release(&mut self, chunk: Chunk) -> Result<std::ops::Range<usize>, EncodeError> {
        if chunk.start + chunk.capacity > self.high_water {
            return Err(EncodeError::InvalidChunk { start: chunk.start });
        }
        self.active = self.active.saturating_sub(chunk.len);
        let end = chunk.start + chunk.capacity;
        for slot in &mut self.data[chunk.start..end] {
            *slot = GlyphInstance::blank();
        }
        self.free.push(Chunk {
            start: chunk.start,
            capacity: chunk.capacity,
            len: 0,
        });
        Ok(chunk.start..end)
    }
}

/// Draw-order indirect table.
///
/// Instance addresses come from chunk allocation history, which is not painter
/// order: a label allocated earlier keeps a lower address even after the caller
/// moves it later in the request list. The GPU therefore draws
/// `0..order.len()` instances and instance `i` reads
/// `instances[order[i]]`, so `order` alone decides overlap.
///
/// Rebuilding is O(rows) and produces one contiguous index list, so a reorder
/// stages `4 * len` bytes and no instance row at all.
#[derive(Debug, Default)]
pub struct OrderTable {
    indices: Vec<u32>,
    /// First index of each slot inside `indices`, for `slot_range`.
    slots: Vec<u32>,
    order: Vec<u32>,
    previous: Vec<u32>,
    len: usize,
}

impl OrderTable {
    /// An empty table sized for `label_capacity` labels.
    pub fn new(label_capacity: usize) -> Self {
        Self {
            indices: Vec::new(),
            slots: vec![u32::MAX; label_capacity],
            order: Vec::with_capacity(label_capacity),
            previous: Vec::new(),
            len: 0,
        }
    }

    /// Draw instance count.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the draw covers no instance.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The whole index list.
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    /// `(first_draw_index, count)` of one slot in the current table.
    pub fn slot_range(&self, slot: u32) -> Option<(usize, usize)> {
        let start = *self.slots.get(slot as usize)?;
        if start == u32::MAX {
            return None;
        }
        let start = start as usize;
        let count = self
            .order
            .iter()
            .skip(start)
            .take_while(|s| **s == slot)
            .count();
        Some((start, count))
    }

    /// Forget the previous contents so the next [`Self::rebuild`] always
    /// reports a full range.
    ///
    /// Used when the device copy is known to be stale (an aborted frame), where
    /// "the table did not change" is true on the CPU but false on the GPU.
    pub fn invalidate(&mut self) {
        self.previous.clear();
    }

    /// Rebuild the table from `(slot, first_instance, row_count)` in painter
    /// order.
    ///
    /// Returns the index range that changed, or `None` when the table is
    /// byte-identical to the previous one. A changed tail reports only the tail;
    /// a reorder reports the whole extent, because every entry can move.
    pub fn rebuild(&mut self, rows: &[(u32, usize, usize)]) -> Option<DirtyRange> {
        self.indices.clear();
        self.order.clear();
        for slot in &mut self.slots {
            *slot = u32::MAX;
        }
        for (slot, first, count) in rows {
            let start = self.indices.len();
            self.slots[*slot as usize] = start as u32;
            self.order.extend(std::iter::repeat_n(*slot, *count));
            for row in 0..*count {
                self.indices.push((*first + row) as u32);
            }
        }
        // Compare against the previous draw count and the entries that exist in
        // both, so an unchanged table reports nothing.
        //
        // An empty `previous` means `invalidate` ran, i.e. the device copy is
        // known stale (an aborted or refused frame). "Byte-identical on the CPU"
        // is then not the question — the GPU has the table only if this frame
        // sends it — so an invalidated table always reports its full extent.
        let new_len = self.indices.len();
        let was_invalidated = self.previous.is_empty() && new_len > 0;
        let changed = was_invalidated
            || new_len != self.len
            || self.indices.iter().zip(&self.previous).any(|(a, b)| a != b);
        self.previous.clear();
        self.previous.extend_from_slice(&self.indices);
        self.len = new_len;
        changed.then(|| DirtyRange::new(0, new_len))
    }
}

/// A half-open range of instance, label or order indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRange {
    /// First index.
    pub start: usize,
    /// One past the last index.
    pub end: usize,
}

impl DirtyRange {
    /// Build a range, normalising an empty range to `end == start`.
    pub fn new(start: usize, end: usize) -> Self {
        Self {
            start,
            end: end.max(start),
        }
    }

    /// Whether the range covers no element.
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }
}

/// Merge sorted or unsorted dirty ranges into the fewest contiguous ranges.
///
/// Adjacent and overlapping ranges join. The result is sorted and
/// non-overlapping, which is what a caller needs to issue one upload per range.
pub fn coalesce(mut ranges: Vec<DirtyRange>) -> Vec<DirtyRange> {
    ranges.retain(|range| !range.is_empty());
    ranges.sort_unstable_by_key(|range| range.start);
    let mut merged: Vec<DirtyRange> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

/// Choose the ranges to upload for one frame.
///
/// Below `max_ranges` the exact merged list is returned. Above it, one range
/// spanning the whole dirty extent is cheaper than many tiny writes, so the
/// caller gets a single range. That trade is explicit here rather than hidden in
/// a call site. The returned ranges describe real staged bytes, so a caller can
/// sum them for an honest byte count.
pub fn plan_uploads(ranges: Vec<DirtyRange>, max_ranges: usize) -> Vec<DirtyRange> {
    let merged = coalesce(ranges);
    if merged.len() <= max_ranges {
        return merged;
    }
    match (merged.first(), merged.last()) {
        (Some(first), Some(last)) => vec![DirtyRange::new(first.start, last.end)],
        _ => Vec::new(),
    }
}

/// Total elements covered by a range list.
pub fn covered(ranges: &[DirtyRange]) -> usize {
    ranges
        .iter()
        .map(|range| range.end.saturating_sub(range.start))
        .sum()
}
