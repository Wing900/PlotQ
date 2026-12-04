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

mod registry;
pub use registry::{RegistryError, TextLabelId, TextLabelRegistry};
use std::sync::Arc;

use crate::text::{ShapedText, StyleKey, TextMetrics};

use super::adapt::GlyphonPlacement;
use super::layout::TextAreaSpec;

// ── Stable identity ───────────────────────────────────────────────────

// ── Clip rectangle ────────────────────────────────────────────────────

/// Clip rectangle in physical pixels: `[left, top, width, height]`.
///
/// Origin is PlotQ display space (bottom-left, +Y up). `None` means the label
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
    /// Convert to a [`TextAreaSpec`], consuming the per-label clip.
    ///
    /// A clip rectangle converts through [`super::clip::clip_to_bounds`], the
    /// single GX-to-glyphon clip conversion, against the same target height
    /// that resolved [`Self::placement`]; a missing clip keeps the
    /// full-target bounds. Protocol fields (id, rotation, painter rank)
    /// drop out here because glyphon has no counterpart for them.
    pub fn to_area_spec(&self, target_width_px: u32, target_height_px: u32) -> TextAreaSpec {
        TextAreaSpec {
            #[cfg(feature = "gpu-text")]
            custom_glyphs: Vec::new(),
            shaped: Arc::clone(&self.shaped),
            placement: self.placement,
            bounds: match self.clip {
                Some(clip) => super::clip::clip_to_bounds(clip, target_height_px),
                None => super::clip::full_target(target_width_px, target_height_px),
            },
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
    /// Horizontal anchor in physical pixels (PlotQ display space).
    pub anchor_x_px: f64,
    /// Vertical anchor in physical pixels (PlotQ display space).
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
            let (pen_x, baseline) = rotate_origin(
                pen_x,
                baseline,
                tick.anchor_x_px,
                tick.anchor_y_px,
                tick.rotation_degrees,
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
            let (pen_x, baseline) = rotate_origin(
                pen_x,
                baseline,
                named.anchor_x_px,
                named.anchor_y_px,
                named.rotation_degrees,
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

fn rotate_origin(x: f64, y: f64, ax: f64, ay: f64, degrees: f64) -> (f64, f64) {
    let (s, c) = degrees.to_radians().sin_cos();
    (
        ax + c * (x - ax) - s * (y - ay),
        ay + s * (x - ax) + c * (y - ay),
    )
}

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
    ///
    /// Hidden labels and labels whose clip is empty (non-positive width or
    /// height) are skipped, so preparation and custom-glyph rotation consume
    /// exactly the same visible sequence.
    pub fn to_area_specs(&self) -> Vec<TextAreaSpec> {
        self.drawable_labels()
            .map(|label| label.to_area_spec(self.target_width_px, self.target_height_px))
            .collect()
    }

    /// Visible labels with nonempty clips, in the same order as area specs.
    pub(crate) fn drawable_labels(&self) -> impl Iterator<Item = &TextLabelSpec> {
        self.labels.iter().filter(|label| {
            label.visible && label.clip.is_none_or(|clip| !super::clip::is_empty(clip))
        })
    }

    /// Labels skipped by [`Self::to_area_specs`] because their clip is empty.
    pub fn empty_clip_count(&self) -> usize {
        self.labels
            .iter()
            .filter(|label| label.clip.is_some_and(super::clip::is_empty))
            .count()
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
