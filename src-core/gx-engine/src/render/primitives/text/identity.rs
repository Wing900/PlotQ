//! C06 text product protocol: stable identity, label specs, batch requests,
//! axis placement mapping, pen-origin resolution and prepared batch metadata.
//!
//! Every type here is device-independent: no `wgpu`, no `glyphon`, no GPU
//! resource. The GPU-side transaction (`TextBatchTransaction`) lives in
//! [`super::batch`] and is gated behind `gpu-text`.
//!
//! # Pipeline
//!
//! ```text
//! ChartLayout (C05)
//!     │  integrator assigns TextLabelId per TickKey / Role
//!     ▼
//! AxisTextPlacement        ← anchor + alignment + shaped handle + id per label
//!     │  into_batch_request (no allocation)
//!     ▼
//! TextBatchRequest          ← identified labels + target dimensions
//!     │  TextBatchTransaction::prepare (gpu-text)
//!     ▼
//! [Pending]
//!     │  encode_into (gpu-text)
//!     ▼
//! commit_after_encode → PreparedTextBatch [Resident]
//! ```

use std::collections::HashMap;
use std::sync::Arc;

use crate::text::{ShapedText, StyleKey, TextMetrics};

use super::adapt::GlyphonPlacement;
use super::layout::TextAreaSpec;

// ── Stable identity ───────────────────────────────────────────────────

/// Stable identity of one text label across frames.
///
/// `slot` identifies a position in the label set; `generation` distinguishes
/// different content that occupied the same slot. A stable frame reuses every
/// id unchanged; a content change bumps the generation via
/// [`TextLabelRegistry::refresh`]; a removal retires the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextLabelId {
    /// Position in the label set, allocated by [`TextLabelRegistry`].
    pub slot: u32,
    /// Content generation of this slot.
    pub generation: u32,
}

impl TextLabelId {
    /// Build an id from its raw parts.
    pub fn new(slot: u32, generation: u32) -> Self {
        Self { slot, generation }
    }
}

/// Failure of a [`TextLabelRegistry`] operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// The id's generation does not match the slot's current generation.
    StaleId {
        /// Slot that was addressed.
        slot: u32,
        /// Generation the caller supplied.
        expected: u32,
        /// Generation the registry currently holds.
        actual: u32,
    },
    /// The slot has never been allocated.
    UnknownSlot {
        /// Slot that was addressed.
        slot: u32,
    },
    /// The slot is already unoccupied; `retire` was called twice.
    DoubleRetire {
        /// Slot that was addressed.
        slot: u32,
    },
    /// A content refresh addressed a slot that has already been retired.
    RetiredSlot {
        /// Retired slot that was addressed.
        slot: u32,
    },
    /// The registry exhausted its slot address space.
    SlotOverflow,
    /// The generation counter would overflow `u32`.
    GenerationOverflow {
        /// Slot that exhausted its generation space.
        slot: u32,
    },
}

impl std::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleId {
                slot,
                expected,
                actual,
            } => write!(
                f,
                "stale id for slot {slot}: expected generation {expected}, current is {actual}"
            ),
            Self::UnknownSlot { slot } => write!(f, "slot {slot} was never allocated"),
            Self::DoubleRetire { slot } => {
                write!(f, "slot {slot} is already retired (double retire)")
            }
            Self::RetiredSlot { slot } => write!(f, "slot {slot} is retired"),
            Self::SlotOverflow => write!(f, "text label slot space is exhausted"),
            Self::GenerationOverflow { slot } => {
                write!(f, "generation overflow for slot {slot}")
            }
        }
    }
}

impl std::error::Error for RegistryError {}

/// Authoritative state of one slot in the registry.
#[derive(Debug, Clone, Copy)]
struct SlotEntry {
    generation: u32,
    occupied: bool,
}

/// Allocates and recycles [`TextLabelId`] slots with authority.
///
/// The registry tracks the generation and occupied state of every slot.
/// Allocation of a recycled slot always increments the generation, so a
/// retired id can never collide with a fresh one. `refresh` and `retire`
/// validate the caller's id against the current generation and reject stale,
/// unknown, or double-retire operations with [`RegistryError`].
#[derive(Debug, Default)]
pub struct TextLabelRegistry {
    next_slot: u32,
    entries: HashMap<u32, SlotEntry>,
    free_slots: Vec<u32>,
}

impl TextLabelRegistry {
    /// Create an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocate a fresh id.
    ///
    /// A recycled slot gets `previous_generation + 1`; a brand-new slot starts
    /// at generation 0.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::GenerationOverflow`] when a recycled slot's
    /// generation would overflow `u32`.
    pub fn allocate(&mut self) -> Result<TextLabelId, RegistryError> {
        if let Some(slot) = self.free_slots.pop() {
            let entry = self
                .entries
                .get_mut(&slot)
                .ok_or(RegistryError::UnknownSlot { slot })?;
            entry.generation = entry
                .generation
                .checked_add(1)
                .ok_or(RegistryError::GenerationOverflow { slot })?;
            entry.occupied = true;
            Ok(TextLabelId {
                slot,
                generation: entry.generation,
            })
        } else {
            let slot = self.next_slot;
            self.next_slot = self
                .next_slot
                .checked_add(1)
                .ok_or(RegistryError::SlotOverflow)?;
            self.entries.insert(
                slot,
                SlotEntry {
                    generation: 0,
                    occupied: true,
                },
            );
            Ok(TextLabelId {
                slot,
                generation: 0,
            })
        }
    }

    /// Bump the generation of an existing id, signalling a content change.
    ///
    /// The caller's id must match the slot's current generation; a stale id
    /// returns [`RegistryError::StaleId`].
    ///
    /// # Errors
    ///
    /// - [`RegistryError::StaleId`] when the id's generation is outdated.
    /// - [`RegistryError::UnknownSlot`] when the slot was never allocated.
    /// - [`RegistryError::GenerationOverflow`] when the generation would
    ///   overflow `u32`.
    pub fn refresh(&mut self, id: TextLabelId) -> Result<TextLabelId, RegistryError> {
        let entry = self
            .entries
            .get_mut(&id.slot)
            .ok_or(RegistryError::UnknownSlot { slot: id.slot })?;
        if entry.generation != id.generation {
            return Err(RegistryError::StaleId {
                slot: id.slot,
                expected: id.generation,
                actual: entry.generation,
            });
        }
        if !entry.occupied {
            return Err(RegistryError::RetiredSlot { slot: id.slot });
        }
        entry.generation = entry
            .generation
            .checked_add(1)
            .ok_or(RegistryError::GenerationOverflow { slot: id.slot })?;
        Ok(TextLabelId {
            slot: id.slot,
            generation: entry.generation,
        })
    }

    /// Mark a slot as unoccupied so a future allocation can recycle it.
    ///
    /// # Errors
    ///
    /// - [`RegistryError::StaleId`] when the id's generation is outdated.
    /// - [`RegistryError::UnknownSlot`] when the slot was never allocated.
    /// - [`RegistryError::DoubleRetire`] when the slot is already unoccupied.
    pub fn retire(&mut self, id: TextLabelId) -> Result<(), RegistryError> {
        let entry = self
            .entries
            .get_mut(&id.slot)
            .ok_or(RegistryError::UnknownSlot { slot: id.slot })?;
        if entry.generation != id.generation {
            return Err(RegistryError::StaleId {
                slot: id.slot,
                expected: id.generation,
                actual: entry.generation,
            });
        }
        if !entry.occupied {
            return Err(RegistryError::DoubleRetire { slot: id.slot });
        }
        entry.occupied = false;
        self.free_slots.push(id.slot);
        Ok(())
    }

    /// Number of slots currently allocated (not retired).
    pub fn active_slots(&self) -> u32 {
        u32::try_from(self.entries.values().filter(|e| e.occupied).count()).unwrap_or(u32::MAX)
    }
}

// ── Clip rectangle ────────────────────────────────────────────────────

/// Clip rectangle in physical pixels: `[left, top, width, height]`.
///
/// Origin is GX display space (bottom-left, +Y up). `None` means the label
/// uses the single full-target clip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRect {
    /// Left edge in physical pixels.
    pub left_px: f64,
    /// Top edge in physical pixels (+Y up).
    pub top_px: f64,
    /// Width in physical pixels.
    pub width_px: f64,
    /// Height in physical pixels.
    pub height_px: f64,
}

// ── Alignment ────────────────────────────────────────────────────────

/// Horizontal alignment of a tick label.
///
/// Mirrors `solve::axes::HorizontalAlign` without importing the solve layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickHorizontalAlign {
    /// Text grows to the right of the anchor.
    Left,
    /// Text is centred on the anchor.
    Center,
    /// Text grows to the left of the anchor.
    Right,
}

/// Vertical alignment of a tick label.
///
/// Mirrors `solve::axes::VerticalAlign` without importing the solve layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickVerticalAlign {
    /// Anchor is the top of the text box.
    Top,
    /// Anchor is the vertical centre of the text box.
    Center,
    /// Anchor is the baseline used for vertical centring.
    CenterBaseline,
    /// Anchor is the text baseline.
    Baseline,
    /// Anchor is the bottom of the text box.
    Bottom,
}

// ── Pen-origin resolution ─────────────────────────────────────────────

/// Resolve a display-space anchor plus alignment into the pen origin and
/// baseline that `GlyphonPlacement::from_gx_baseline` consumes.
///
/// Alignment is resolved against the measured ink bounds. This matches the
/// box used by C05 for collision and margin solving, including glyph bearing.
///
/// Vertical alignment converts the anchor into a baseline height:
/// - `Top`: the ink top touches the anchor.
/// - `Bottom`: the ink bottom touches the anchor.
/// - `Center` / `CenterBaseline`: the ink centre touches the anchor.
/// - `Baseline`: baseline = anchor.
pub fn resolve_pen_origin(
    anchor_x_px: f64,
    anchor_y_px: f64,
    align_h: TickHorizontalAlign,
    align_v: TickVerticalAlign,
    metrics: &TextMetrics,
) -> (f64, f64) {
    let ink = metrics.ink_or_empty();
    let pen_x = match align_h {
        TickHorizontalAlign::Left => anchor_x_px - ink.min_x,
        TickHorizontalAlign::Center => anchor_x_px - (ink.min_x + ink.max_x) / 2.0,
        TickHorizontalAlign::Right => anchor_x_px - ink.max_x,
    };
    let baseline = match align_v {
        TickVerticalAlign::Top => anchor_y_px - ink.max_y,
        TickVerticalAlign::Bottom => anchor_y_px - ink.min_y,
        TickVerticalAlign::Center | TickVerticalAlign::CenterBaseline => {
            anchor_y_px - (ink.min_y + ink.max_y) / 2.0
        }
        TickVerticalAlign::Baseline => anchor_y_px,
    };
    (pen_x, baseline)
}

// ── Label spec ────────────────────────────────────────────────────────

/// One identified text label ready for GPU placement.
#[derive(Debug, Clone)]
pub struct TextLabelSpec {
    /// Stable identity for incremental updates.
    pub id: TextLabelId,
    /// Shaped layout shared with the CPU path.
    pub shaped: Arc<ShapedText>,
    /// glyphon top-left corner in physical pixels.
    pub placement: GlyphonPlacement,
    /// Text color as sRGB8.
    pub color: [u8; 4],
    /// Rotation in degrees. Must be 0.0 in the first version; non-zero is
    /// rejected by the batch with [`TextRenderError::UnsupportedRotation`].
    pub rotation_degrees: f64,
    /// Whether the label is visible. Hidden labels are filtered out before
    /// the batch is built.
    pub visible: bool,
    /// Clip rectangle, or `None` for the full-target clip.
    pub clip: Option<ClipRect>,
    /// Painter-rank for ordered draw within the text pass.
    pub painter_rank: u32,
}

impl TextLabelSpec {
    /// Convert to a [`TextAreaSpec`] (dropping id and protocol fields).
    pub fn to_area_spec(&self) -> TextAreaSpec {
        TextAreaSpec {
            shaped: Arc::clone(&self.shaped),
            placement: self.placement,
            color: self.color,
            style: self.shaped.style(),
        }
    }

    /// Cache identity shared with [`TextAreaSpec::cache_identity`].
    pub fn cache_identity(&self) -> (String, StyleKey) {
        (self.shaped.text().to_string(), self.shaped.style())
    }

    /// Glyph count of this label.
    pub fn glyph_count(&self) -> usize {
        self.shaped.glyph_count()
    }
}

// ── Axis text placement ───────────────────────────────────────────────

/// Placement of one tick label in display space.
///
/// The integrator assigns a stable [`TextLabelId`] per C05 `TickKey` and
/// carries it here. `into_batch_request` does not allocate new ids.
#[derive(Debug, Clone)]
pub struct TickLabelPlacement {
    /// Stable identity assigned by the integrator.
    pub id: TextLabelId,
    /// Horizontal anchor in physical pixels (GX display space).
    pub anchor_x_px: f64,
    /// Vertical anchor in physical pixels (GX display space).
    pub anchor_y_px: f64,
    /// Horizontal alignment of the anchor.
    pub horizontal_align: TickHorizontalAlign,
    /// Vertical alignment of the anchor.
    pub vertical_align: TickVerticalAlign,
    /// Rotation around the anchor in degrees.
    pub rotation_degrees: f64,
    /// Shaped layout for this label's text.
    pub shaped: Arc<ShapedText>,
    /// Text color as sRGB8.
    pub color: [u8; 4],
    /// Whether this tick label is visible. Invisible labels are filtered out.
    pub visible: bool,
    /// Clip rectangle, or `None` for the full-target clip.
    pub clip: Option<ClipRect>,
    /// Painter-rank for ordered draw.
    pub painter_rank: u32,
}

/// Placement of a named label (axis name, title, offset text).
///
/// Named labels carry the same explicit anchor contract as tick labels.
#[derive(Debug, Clone)]
pub struct NamedLabelPlacement {
    /// Stable identity assigned by the integrator.
    pub id: TextLabelId,
    /// Pen start x in physical pixels.
    pub anchor_x_px: f64,
    /// Vertical anchor in physical pixels.
    pub anchor_y_px: f64,
    /// Horizontal alignment of the anchor.
    pub horizontal_align: TickHorizontalAlign,
    /// Vertical alignment of the anchor.
    pub vertical_align: TickVerticalAlign,
    /// Rotation around the anchor in degrees.
    pub rotation_degrees: f64,
    /// Shaped layout for this label's text.
    pub shaped: Arc<ShapedText>,
    /// Text color as sRGB8.
    pub color: [u8; 4],
    /// Whether this label is visible.
    pub visible: bool,
    /// Clip rectangle, or `None` for the full-target clip.
    pub clip: Option<ClipRect>,
    /// Painter-rank for ordered draw.
    pub painter_rank: u32,
}

/// All text placements for one axes, derived from `ChartLayout`.
///
/// The integrator builds this by reading C05's `LaidOutTick` anchors and
/// shaped handles. Each label already carries its [`TextLabelId`]; C06
/// converts placements to a [`TextBatchRequest`] without allocating new ids.
#[derive(Debug, Clone, Default)]
pub struct AxisTextPlacement {
    /// Tick labels in display order.
    pub tick_labels: Vec<TickLabelPlacement>,
    /// Axis-name labels in painter order (normally X then Y).
    pub axis_names: Vec<NamedLabelPlacement>,
    /// Figure or axes title, if present.
    pub title: Option<NamedLabelPlacement>,
    /// Formatter offset labels in painter order.
    pub offset_texts: Vec<NamedLabelPlacement>,
}

impl AxisTextPlacement {
    /// Total label count (tick + named, including invisible).
    pub fn label_count(&self) -> usize {
        self.tick_labels.len()
            + self.axis_names.len()
            + self.title.is_some() as usize
            + self.offset_texts.len()
    }

    /// Whether the placement carries no labels.
    pub fn is_empty(&self) -> bool {
        self.label_count() == 0
    }

    /// Convert to a [`TextBatchRequest`], using the pre-assigned ids.
    ///
    /// Invisible labels (`visible == false`) are filtered out. Alignment is
    /// resolved through [`resolve_pen_origin`] for every label. The result is
    /// stably ordered by painter rank before it enters the render batch.
    pub fn into_batch_request(
        self,
        target_width_px: u32,
        target_height_px: u32,
    ) -> TextBatchRequest {
        let mut labels = Vec::new();

        for tick in self.tick_labels {
            if !tick.visible {
                continue;
            }
            let (pen_x, baseline) = resolve_pen_origin(
                tick.anchor_x_px,
                tick.anchor_y_px,
                tick.horizontal_align,
                tick.vertical_align,
                &tick.shaped.metrics,
            );
            let placement = GlyphonPlacement::from_gx_baseline(
                pen_x,
                baseline,
                tick.shaped.metrics.ascent_px,
                target_height_px,
            );
            labels.push(TextLabelSpec {
                id: tick.id,
                shaped: tick.shaped,
                placement,
                color: tick.color,
                rotation_degrees: tick.rotation_degrees,
                visible: true,
                clip: tick.clip,
                painter_rank: tick.painter_rank,
            });
        }

        let named_labels = self
            .axis_names
            .into_iter()
            .chain(self.title)
            .chain(self.offset_texts);
        for named in named_labels {
            if !named.visible {
                continue;
            }
            let (pen_x, baseline) = resolve_pen_origin(
                named.anchor_x_px,
                named.anchor_y_px,
                named.horizontal_align,
                named.vertical_align,
                &named.shaped.metrics,
            );
            let placement = GlyphonPlacement::from_gx_baseline(
                pen_x,
                baseline,
                named.shaped.metrics.ascent_px,
                target_height_px,
            );
            labels.push(TextLabelSpec {
                id: named.id,
                shaped: named.shaped,
                placement,
                color: named.color,
                rotation_degrees: named.rotation_degrees,
                visible: true,
                clip: named.clip,
                painter_rank: named.painter_rank,
            });
        }

        labels.sort_by_key(|label| label.painter_rank);
        TextBatchRequest {
            labels,
            target_width_px,
            target_height_px,
        }
    }
}

// ── Batch request ─────────────────────────────────────────────────────

/// A batch of text labels to prepare for one frame.
#[derive(Debug, Clone)]
pub struct TextBatchRequest {
    /// Identified labels in draw order.
    pub labels: Vec<TextLabelSpec>,
    /// Target width in physical pixels.
    pub target_width_px: u32,
    /// Target height in physical pixels.
    pub target_height_px: u32,
}

impl TextBatchRequest {
    /// Whether the batch carries no labels.
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }

    /// Number of labels in this batch.
    pub fn label_count(&self) -> usize {
        self.labels.len()
    }

    /// IDs of every label in this batch, in order.
    pub fn ids(&self) -> Vec<TextLabelId> {
        self.labels.iter().map(|s| s.id).collect()
    }

    /// Convert all labels to [`TextAreaSpec`]s (dropping protocol fields).
    pub fn to_area_specs(&self) -> Vec<TextAreaSpec> {
        self.labels.iter().map(|s| s.to_area_spec()).collect()
    }

    /// Total glyph count across every label.
    pub fn total_glyphs(&self) -> usize {
        self.labels.iter().map(|s| s.glyph_count()).sum()
    }

    /// Whether any label requests a non-zero rotation.
    pub fn has_rotation(&self) -> bool {
        self.labels.iter().any(|s| s.rotation_degrees != 0.0)
    }

    /// Whether any label requests a per-label clip rectangle.
    pub fn has_clip(&self) -> bool {
        self.labels.iter().any(|spec| spec.clip.is_some())
    }
}

// ── Prepared batch metadata ───────────────────────────────────────────

/// State of a prepared text batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchState {
    /// Prepared but not yet encoded.
    Pending,
    /// Encoded and committed to the frame.
    Resident,
    /// Aborted; the batch was discarded.
    Aborted,
}

/// Per-batch statistics (no GPU resources).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextBatchStats {
    /// Labels in this batch.
    pub labels: usize,
    /// Layout glyphs across every label.
    pub glyphs: usize,
    /// Cosmic buffers built during this prepare.
    pub buffers_built: u64,
    /// Distinct cosmic buffers resident after this prepare.
    pub distinct_buffers: usize,
    /// Shaping calls delta for this batch (after minus before).
    pub shaping_calls_delta: u64,
    /// Labels skipped because their buffer was missing and not built.
    pub skipped: usize,
}

/// Metadata of a prepared text batch (no GPU resources).
#[derive(Debug, Clone)]
pub struct PreparedTextBatch {
    /// IDs of every label in this batch, in order.
    pub ids: Vec<TextLabelId>,
    /// Current state of the batch.
    pub state: BatchState,
    /// Statistics from the prepare step.
    pub stats: TextBatchStats,
}

impl PreparedTextBatch {
    /// Whether the batch is in the given state.
    pub fn is_state(&self, state: BatchState) -> bool {
        self.state == state
    }
}
