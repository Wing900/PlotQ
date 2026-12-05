//! Resident label store: the CPU-side authority for one text batch.
//!
//! The store answers one question per frame: *what changed, and how little can
//! be re-uploaded because of it?* It holds one entry per live label slot with
//! the label's identity, its uniform state and its resolved glyph references.
//!
//! # Why a change list instead of a scan
//!
//! The slot array is sized for the maximum label count, so scanning it every
//! frame is a fixed cost that dominates a small scene. Instead the store keeps
//! a list of the slots that were live last frame and a per-slot frame stamp.
//! Both passes are proportional to the live label count:
//!
//! ```text
//! pass 1  stamp every requested slot, build the next live list in request order
//! pass 2  walk last frame's list, retire anything left unstamped
//! pass 3  diff each request against its resident entry, append to the change list
//! ```
//!
//! Request order is preserved because painter order is visible: a label the
//! caller listed first must still draw first. The store reports whether that
//! order changed so the encoder can update the draw-order indices without
//! touching any glyph instance.
//!
//! # The change list
//!
//! The store never asks the encoder to "rebuild the frame". It names exactly
//! the work that is needed:
//!
//! ```text
//! uniform_labels      label uniforms to rewrite (move, recolour, clip)
//! full_glyph_labels   labels whose whole row set is new (first frame, reshape)
//! glyph_rows          (slot, row) pairs whose instance bytes differ
//! shortened           (slot, new_len) whose tail rows must be blanked
//! retired_slots       labels that vanished; their chunk is released
//! order_changed       painter order moved; only the order indices are rewritten
//! ```
//!
//! A stable frame produces none of them. An integer move produces one uniform.
//! A bucket change produces exactly the rows it moved. That is what makes the
//! counters honest: `glyph_rewrites` is the number of instance rows the
//! encoder will actually restage, not a logical event count.
//!
//! # What is *not* here
//!
//! No `wgpu`, no atlas, no pipeline. This module decides *what* changed; the
//! encoder decides how to move it to the device. A store that cannot be tested
//! without a GPU would be the wrong shape for this layer.

use crate::render::primitives::text::identity::{ClipRect, TextLabelId};
use crate::text::{ShapedText, TextMetrics};

use super::key::{ResidentGlyph, ResidentGlyphKey, ResidentGlyphRef};

/// Per-label data the shader reads, in PlotQ display pixels.
///
/// This is the CPU mirror of the GPU uniform. It holds no pointer and no
/// handle: the encoder writes these fields into the instance buffer, and the
/// store compares them to decide whether a write is needed at all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelUniform {
    /// Pen origin, horizontal, in target pixels.
    pub pen_x: f64,
    /// Baseline height above the PlotQ target origin, in pixels.
    pub baseline_y: f64,
    /// Label colour as sRGB8 straight (not premultiplied).
    pub color: [u8; 4],
    /// Clip rectangle, or `None` for the full target.
    pub clip: Option<ClipRect>,
    /// `1` when visible, `0` when the label is retired this frame.
    pub visible: u32,
    /// Painter rank as the caller declared it, for read-back only.
    ///
    /// It does not decide draw order: request order does, and the encoder
    /// tracks that in its own order table, so a changed rank costs one order
    /// index rather than a uniform rewrite.
    pub painter_rank: u32,
}

impl LabelUniform {
    /// Fields that affect geometry, clip and visibility.
    ///
    /// An integer move changes `pen_x` or `baseline_y` and nothing here needs
    /// re-shaping, so the store compares this projection to decide whether the
    /// label moved without changing what it says.
    pub fn geometry_eq(&self, other: &Self) -> bool {
        self.pen_x.to_bits() == other.pen_x.to_bits()
            && self.baseline_y.to_bits() == other.baseline_y.to_bits()
            && self.clip == other.clip
            && self.visible == other.visible
    }

    /// Fields that affect colour only.
    pub fn color_eq(&self, other: &Self) -> bool {
        self.color == other.color
    }
}

/// One live label slot.
#[derive(Debug, Clone)]
pub struct LabelEntry {
    /// Stable identity, including the content generation.
    pub id: TextLabelId,
    /// Layout this label was built from, shared with the CPU path.
    pub shaped: std::sync::Arc<ShapedText>,
    /// Uniform mirror written to the instance buffer.
    pub uniform: LabelUniform,
    /// Metrics of the layout, cached so alignment never re-measures.
    pub metrics: TextMetrics,
    /// Resolved glyph references, one per glyph in visual order.
    pub glyphs: Vec<ResidentGlyph>,
}

/// A label the caller described this frame.
///
/// The caller supplies the shaped handle it already owns; the store never
/// shapes. `uniform` is the caller's requested state, and the store reports
/// back which parts differ from what it has.
#[derive(Debug, Clone)]
pub struct LabelRequest {
    /// Stable identity for this slot.
    pub id: TextLabelId,
    /// Shaped layout, shared with the CPU path.
    pub shaped: std::sync::Arc<ShapedText>,
    /// Requested uniform state.
    pub uniform: LabelUniform,
    /// Resolved glyph references the caller computed for this layout.
    ///
    /// The caller owns glyph placement because it alone knows the rotation and
    /// the atlas. The store stores them and compares keys, so a stable frame
    /// produces no work here.
    pub glyphs: Vec<ResidentGlyph>,
}

/// What one frame of updating actually did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StoreStats {
    /// Labels present in the request.
    pub live_labels: usize,
    /// Labels that were live last frame and are not in this request.
    pub retired_labels: usize,
    /// Labels whose shaped layout changed identity.
    pub content_changed: usize,
    /// Labels whose geometry moved.
    pub position_changed: usize,
    /// Labels whose colour changed.
    pub color_changed: usize,
    /// Glyph instance rows that must be rewritten because a byte changed.
    pub glyph_rewrites: usize,
    /// Glyph instance rows that are byte-identical to the previous frame.
    pub glyph_unchanged: usize,
    /// Frames in which the painter order moved.
    pub order_changes: usize,
}

/// Result of one store update.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreUpdate {
    /// Counters for this frame.
    pub stats: StoreStats,
    /// Slots whose uniform must be written, in request order.
    pub uniform_labels: Vec<u32>,
    /// Slots whose whole live row set must be written, in request order.
    pub full_glyph_labels: Vec<u32>,
    /// `(slot, row)` pairs whose instance bytes changed. The encoder coalesces
    /// adjacent rows into upload spans; the store names rows, not ranges.
    pub glyph_rows: Vec<(u32, u32)>,
    /// Slots whose visible row count shrank, with the new length.
    pub shortened: Vec<(u32, u32)>,
    /// Slots retired this frame, in the order they were retired.
    pub retired_slots: Vec<u32>,
    /// Whether the painter order changed since the previous frame.
    pub order_changed: bool,
}

impl StoreUpdate {
    /// Whether the frame needs no device work at all beyond the draw.
    pub fn is_empty(&self) -> bool {
        self.uniform_labels.is_empty()
            && self.full_glyph_labels.is_empty()
            && self.glyph_rows.is_empty()
            && self.shortened.is_empty()
            && self.retired_slots.is_empty()
            && !self.order_changed
    }
}

/// Failure of a store operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// Two requests named the same slot in one frame.
    DuplicateSlot {
        /// The slot named twice.
        slot: u32,
    },
    /// A request's generation is older than the resident one.
    StaleGeneration {
        /// Slot that was addressed.
        slot: u32,
        /// Generation the request carried.
        requested: u32,
        /// Generation the store holds.
        resident: u32,
    },
    /// A request's slot index is outside the configured capacity.
    SlotOutOfRange {
        /// Slot that was addressed.
        slot: u32,
        /// Configured capacity.
        capacity: u32,
    },
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateSlot { slot } => write!(f, "label slot {slot} appears twice"),
            Self::StaleGeneration {
                slot,
                requested,
                resident,
            } => write!(
                f,
                "stale generation for slot {slot}: request {requested} < resident {resident}"
            ),
            Self::SlotOutOfRange { slot, capacity } => {
                write!(f, "label slot {slot} is outside capacity {capacity}")
            }
        }
    }
}

impl std::error::Error for StoreError {}

/// The resident label store.
///
/// One store owns one label set for one renderer. It never allocates per frame:
/// the live list, the stamp array and the change lists all persist and are
/// reused.
#[derive(Debug)]
pub struct ResidentStore {
    /// Slot table, indexed by slot. Sized to `capacity` at construction.
    slots: Vec<Option<LabelEntry>>,
    /// Slots live last frame, in request order.
    live: Vec<u32>,
    /// Recycled buffer for the next frame's `live`.
    live_scratch: Vec<u32>,
    /// Per-slot frame stamp used to detect retired labels without a search.
    stamp: Vec<u32>,
    /// Monotonic frame counter for `stamp`.
    epoch: u32,
    /// Configured slot capacity.
    capacity: u32,
    /// Cumulative counters for diagnostics.
    total_content_changes: u64,
    total_position_changes: u64,
    total_color_changes: u64,
    total_retired: u64,
    total_order_changes: u64,
    /// The change list of the last successful frame, reused so a frame
    /// allocates nothing.
    update: StoreUpdate,
}

impl ResidentStore {
    /// Create a store with room for `capacity` label slots.
    ///
    /// The capacity is the maximum label count the caller will ever send, not
    /// the current count. Sizing it once keeps every later frame allocation
    /// free.
    pub fn new(capacity: u32) -> Self {
        let capacity_usize = capacity as usize;
        Self {
            slots: (0..capacity_usize).map(|_| None).collect(),
            live: Vec::with_capacity(capacity_usize),
            live_scratch: Vec::with_capacity(capacity_usize),
            stamp: vec![0; capacity_usize],
            epoch: 0,
            capacity,
            total_content_changes: 0,
            total_position_changes: 0,
            total_color_changes: 0,
            total_retired: 0,
            total_order_changes: 0,
            update: StoreUpdate::default(),
        }
    }

    /// Configured slot capacity.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Number of labels live after the last update.
    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    /// Slots live after the last update, in painter order.
    pub fn live_slots(&self) -> &[u32] {
        &self.live
    }

    /// One live label, if the slot is occupied.
    pub fn entry(&self, slot: u32) -> Option<&LabelEntry> {
        self.slots.get(slot as usize).and_then(Option::as_ref)
    }

    /// Update only a validated resident label's parameters, retaining its glyphs.
    pub(crate) fn update_uniform(&mut self, slot: u32, uniform: LabelUniform) {
        if let Some(entry) = self.slots.get_mut(slot as usize).and_then(Option::as_mut) {
            self.total_position_changes += u64::from(!entry.uniform.geometry_eq(&uniform));
            self.total_color_changes += u64::from(!entry.uniform.color_eq(&uniform));
            entry.uniform = uniform;
        }
    }

    /// Cumulative content changes since construction.
    pub fn total_content_changes(&self) -> u64 {
        self.total_content_changes
    }

    /// Cumulative position changes since construction.
    pub fn total_position_changes(&self) -> u64 {
        self.total_position_changes
    }

    /// Cumulative colour changes since construction.
    pub fn total_color_changes(&self) -> u64 {
        self.total_color_changes
    }

    /// Cumulative retired labels since construction.
    pub fn total_retired(&self) -> u64 {
        self.total_retired
    }

    /// Cumulative painter-order changes since construction.
    pub fn total_order_changes(&self) -> u64 {
        self.total_order_changes
    }

    /// The change list of the last successful [`Self::apply`].
    pub fn last_update(&self) -> &StoreUpdate {
        &self.update
    }

    /// Apply one frame of requests.
    ///
    /// Labels absent from `requests` are retired. The request order becomes the
    /// new painter order. Nothing is allocated: every buffer is taken from
    /// `self`, used, and put back.
    ///
    /// # Errors
    ///
    /// - [`StoreError::SlotOutOfRange`] when a slot exceeds the capacity.
    /// - [`StoreError::DuplicateSlot`] when two requests name the same slot.
    /// - [`StoreError::StaleGeneration`] when a request's generation is older
    ///   than the resident one, which would make a stale handle hit a newer
    ///   label.
    ///
    /// A failed call leaves the resident slot table and live list untouched;
    /// only the per-slot epoch stamp is advanced, which the next successful
    /// call overwrites.
    pub fn apply(&mut self, requests: &[LabelRequest]) -> Result<&StoreUpdate, StoreError> {
        self.epoch = self.epoch.wrapping_add(1);
        let epoch = self.epoch;
        // Reuse last frame's change list: taking it out leaves the store free
        // to borrow `self.slots` mutably while the list is filled.
        let mut update = std::mem::take(&mut self.update);
        update.stats = StoreStats::default();
        update.uniform_labels.clear();
        update.full_glyph_labels.clear();
        update.glyph_rows.clear();
        update.shortened.clear();
        update.retired_slots.clear();
        update.order_changed = false;

        // Pass 1: validate and stamp. The live list is rebuilt in request order
        // so painter order is exactly what the caller asked for.
        let mut live = std::mem::take(&mut self.live_scratch);
        live.clear();
        for request in requests {
            let slot = request.id.slot;
            if slot >= self.capacity {
                self.live_scratch = live;
                self.update = update;
                return Err(StoreError::SlotOutOfRange {
                    slot,
                    capacity: self.capacity,
                });
            }
            let index = slot as usize;
            if self.stamp[index] == epoch {
                self.live_scratch = live;
                self.update = update;
                return Err(StoreError::DuplicateSlot { slot });
            }
            self.stamp[index] = epoch;
            if let Some(existing) = self.slots[index].as_ref()
                && request.id.generation < existing.id.generation
            {
                self.live_scratch = live;
                self.update = update;
                return Err(StoreError::StaleGeneration {
                    slot,
                    requested: request.id.generation,
                    resident: existing.id.generation,
                });
            }
            live.push(slot);
        }

        // Order changes once per frame, detected by comparing the new live
        // list with last frame's. Both are O(live), and an unchanged frame
        // stops at the first differing element (usually the length check).
        let order_changed =
            live.len() != self.live.len() || live.iter().zip(&self.live).any(|(a, b)| a != b);
        if order_changed {
            update.stats.order_changes = 1;
            update.order_changed = true;
            self.total_order_changes += 1;
        }

        // Pass 2: retire anything live last frame that the request dropped.
        for read in 0..self.live.len() {
            let slot = self.live[read];
            if self.stamp[slot as usize] == epoch {
                continue;
            }
            if self.slots[slot as usize].take().is_some() {
                update.retired_slots.push(slot);
                update.stats.retired_labels += 1;
                self.total_retired += 1;
            }
        }

        // Pass 3: apply the requests, appending exactly the work each needs.
        for request in requests {
            let index = request.id.slot as usize;
            self.apply_one(index, request, &mut update);
        }

        update.stats.live_labels = live.len();
        self.live_scratch = std::mem::take(&mut self.live);
        self.live = live;
        self.update = update;
        Ok(&self.update)
    }

    fn apply_one(&mut self, index: usize, request: &LabelRequest, update: &mut StoreUpdate) {
        let slot = request.id.slot;
        match self.slots[index].as_mut() {
            None => {
                // A new label always needs its uniform and every row written.
                update.stats.content_changed += 1;
                self.total_content_changes += 1;
                update.stats.glyph_rewrites += request.glyphs.len();
                update.uniform_labels.push(slot);
                update.full_glyph_labels.push(slot);
                self.slots[index] = Some(LabelEntry {
                    id: request.id,
                    shaped: std::sync::Arc::clone(&request.shaped),
                    uniform: request.uniform,
                    metrics: request.shaped.metrics.clone(),
                    glyphs: request.glyphs.clone(),
                });
            }
            Some(existing) => {
                let same_layout = std::sync::Arc::ptr_eq(&existing.shaped, &request.shaped);
                if !same_layout {
                    update.stats.content_changed += 1;
                    self.total_content_changes += 1;
                }
                let geometry_changed = !existing.uniform.geometry_eq(&request.uniform);
                let color_changed = !existing.uniform.color_eq(&request.uniform);
                if geometry_changed {
                    update.stats.position_changed += 1;
                    self.total_position_changes += 1;
                }
                if color_changed {
                    update.stats.color_changed += 1;
                    self.total_color_changes += 1;
                }
                if geometry_changed
                    || color_changed
                    || existing.metrics.ascent_px.to_bits()
                        != request.shaped.metrics.ascent_px.to_bits()
                    || existing.uniform.painter_rank != request.uniform.painter_rank
                {
                    update.uniform_labels.push(slot);
                }

                // A reshape can change every row, so it is reported as a full
                // write. Otherwise the diff names only the rows that differ:
                // a stable frame appends nothing, and a bucket change appends
                // exactly the glyph it moved.
                let mut rows_changed = false;
                if same_layout {
                    let shared = existing.glyphs.len().min(request.glyphs.len());
                    for row in 0..shared {
                        if glyph_eq(&existing.glyphs[row], &request.glyphs[row]) {
                            update.stats.glyph_unchanged += 1;
                        } else {
                            update.glyph_rows.push((slot, row as u32));
                            update.stats.glyph_rewrites += 1;
                            rows_changed = true;
                        }
                    }
                    if request.glyphs.len() > existing.glyphs.len() {
                        // A longer list under the same layout cannot happen from
                        // the overlay (a longer list means a new layout handle),
                        // but a caller may build one: write the whole row set so
                        // the new tail is not left stale.
                        update.full_glyph_labels.push(slot);
                        update.stats.glyph_rewrites += request.glyphs.len() - shared;
                    } else if request.glyphs.len() < existing.glyphs.len() {
                        update.shortened.push((slot, request.glyphs.len() as u32));
                    }
                } else {
                    update.full_glyph_labels.push(slot);
                    update.stats.glyph_rewrites += request.glyphs.len();
                }

                existing.id = request.id;
                existing.shaped = std::sync::Arc::clone(&request.shaped);
                existing.uniform = request.uniform;
                existing.metrics = request.shaped.metrics.clone();
                if !same_layout || rows_changed || existing.glyphs.len() != request.glyphs.len() {
                    existing.glyphs.clone_from(&request.glyphs);
                }
            }
        }
    }
}

/// One resident glyph equals another when its bitmap, offsets and advance do.
///
/// The key carries the quarter turn, so a turn change is a reference change and
/// therefore a row rewrite. Position is compared bit-for-bit because a
/// subpixel move that rounds to the same bucket still shifts the quad.
pub(crate) fn glyph_eq(a: &ResidentGlyph, b: &ResidentGlyph) -> bool {
    a.x.to_bits() == b.x.to_bits()
        && a.y.to_bits() == b.y.to_bits()
        && a.advance_px.to_bits() == b.advance_px.to_bits()
        && a.glyph_ref == b.glyph_ref
}

/// Build a glyph reference from a key and the atlas generation that bound it.
pub fn glyph_ref(key: ResidentGlyphKey, slot_generation: u32) -> ResidentGlyphRef {
    ResidentGlyphRef {
        key,
        slot_generation,
    }
}
