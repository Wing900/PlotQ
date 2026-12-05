//! Device-independent chart-axis product output (C05 product slice).
//!
//! [`ChartLayout`] is the single value a renderer consumes to draw every axis
//! piece of one two-dimensional chart: the final plot rectangle, the four
//! spines, both major tick sets with stable identities, per-label placement
//! and visibility, and the title/axis-name slots. It holds no device, no
//! glyph handle and no font state; the coordinate convention of every field
//! is PlotQ display space: bottom-left origin, `+y` up, `f64` physical pixels,
//! DPR already applied.
//!
//! ```text
//! ChartRequest
//!     -> MaxNLocator / ScalarFormatter          (existing, unchanged)
//!     -> joint X/Y convergence on one candidate rectangle
//!     -> combined margins -> final plot rect
//!     -> finalized anchors, boxes, segments and visibility
//!     -> ChartLayout
//! ```
//!
//! # Identity contract
//!
//! [`TickKey`] is the logical value plus its quantized index on the locator's
//! step grid. The grid index is an exact `i64` (`round(value / step)`), so it
//! never wraps for negative ticks and survives pans and zooms that keep the
//! step; the canonical value bits are carried as a second component so a
//! value change is always a key change even when the index saturates. Array
//! indexes are never part of an identity. `-0.0` is normalized to `0.0` and
//! non-finite values are rejected at the request boundary; the key adds a
//! debug assertion as defence in depth.
//!
//! # Revision contract
//!
//! `solve_revision` bumps whenever ticks, labels or placements are
//! recomputed; it never changes because of a color change or a curve update
//! under a fixed view. `layout_revision` is the sum of the six per-state
//! revisions of both axes; a consumer caches derived work against it and
//! re-derives only what the bump requires.

use std::sync::Arc;

use super::display::{DisplayPoint, DisplaySegment};
use super::layout::collision::HideReason;
use super::layout::state::StateRevisions;
use super::solution::{HorizontalAlign, SpineSide, Spines, VerticalAlign};
use super::{AxesRect, AxisName, YLabelSide};

/// Layout slot of the title text.
///
/// The slot carries the anchor and the measured line box, so a renderer can
/// place the string without re-running any layout math. Content may be empty,
/// in which case the slot is still reported but marked empty.
#[derive(Debug, Clone, PartialEq)]
pub struct TitleSlot {
    text: Arc<str>,
    anchor_x_px: f64,
    anchor_y_px: f64,
    line_height_px: f64,
}

impl TitleSlot {
    /// Build a slot. `anchor_y_px` is the bottom edge of the title's line box.
    pub(crate) fn new(
        text: Arc<str>,
        anchor_x_px: f64,
        anchor_y_px: f64,
        line_height_px: f64,
    ) -> Self {
        Self {
            text,
            anchor_x_px,
            anchor_y_px,
            line_height_px,
        }
    }

    /// Title text, possibly empty.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether the slot carries content.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Horizontal centre of the plot rectangle.
    pub fn anchor_x_px(&self) -> f64 {
        self.anchor_x_px
    }

    /// Bottom edge of the title line box in display pixels.
    pub fn anchor_y_px(&self) -> f64 {
        self.anchor_y_px
    }

    /// Line box height in physical pixels, zero for an empty title.
    pub fn line_height_px(&self) -> f64 {
        self.line_height_px
    }
}

/// Layout slot of one axis-name text.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisNameSlot {
    axis: AxisName,
    text: Arc<str>,
    anchor_x_px: f64,
    anchor_y_px: f64,
    line_height_px: f64,
    rotation_degrees: f64,
}

impl AxisNameSlot {
    /// Build a slot. `anchor_*` is the centre of the axis-name line box.
    pub(crate) fn new(
        axis: AxisName,
        text: Arc<str>,
        anchor_x_px: f64,
        anchor_y_px: f64,
        line_height_px: f64,
        rotation_degrees: f64,
    ) -> Self {
        Self {
            axis,
            text,
            anchor_x_px,
            anchor_y_px,
            line_height_px,
            rotation_degrees,
        }
    }

    /// Which axis the name belongs to.
    pub fn axis(&self) -> AxisName {
        self.axis
    }

    /// Axis-name text, possibly empty.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether the slot carries content.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Horizontal anchor in display pixels.
    pub fn anchor_x_px(&self) -> f64 {
        self.anchor_x_px
    }

    /// Vertical anchor in display pixels.
    pub fn anchor_y_px(&self) -> f64 {
        self.anchor_y_px
    }

    /// Line box height in physical pixels, zero when there is no name.
    pub fn line_height_px(&self) -> f64 {
        self.line_height_px
    }

    /// Rotation of the name about its anchor, in degrees.
    ///
    /// The x name stays at `0`; the default y name is `90` so it runs along
    /// the spine. A zero rotation is the exact value the request carried.
    pub fn rotation_degrees(&self) -> f64 {
        self.rotation_degrees
    }
}

/// Layout slot of the formatter offset text of one axis.
///
/// The slot carries the anchor, the alignment pair, the rotation and the
/// visibility the renderer consumes directly. The anchor convention follows
/// Matplotlib 3.11.2 `Axis._update_offset_text_position`
/// (`lib/matplotlib/axis.py`, Matplotlib/PSF license): an x offset hangs at
/// the right end below the union of the tick-label boxes, a y offset sits at
/// the top of the label side, both one pad away in physical pixels. Only the
/// behaviour and the placement formulas were borrowed; no Python source is
/// reproduced.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetTextSlot {
    axis: AxisName,
    text: Arc<str>,
    anchor_x_px: f64,
    anchor_y_px: f64,
    horizontal_align: HorizontalAlign,
    vertical_align: VerticalAlign,
    rotation_degrees: f64,
    visible: bool,
}

impl OffsetTextSlot {
    /// Build a slot; the anchor and alignments are decided by the layout.
    pub(crate) fn new(
        axis: AxisName,
        text: Arc<str>,
        anchor: (f64, f64),
        horizontal_align: HorizontalAlign,
        vertical_align: VerticalAlign,
        rotation_degrees: f64,
        visible: bool,
    ) -> Self {
        Self {
            axis,
            text,
            anchor_x_px: anchor.0,
            anchor_y_px: anchor.1,
            horizontal_align,
            vertical_align,
            rotation_degrees,
            visible,
        }
    }

    /// Which axis the offset text belongs to.
    pub fn axis(&self) -> AxisName {
        self.axis
    }

    /// Offset text, possibly empty.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether the slot carries content.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Horizontal anchor in display pixels.
    pub fn anchor_x_px(&self) -> f64 {
        self.anchor_x_px
    }

    /// Vertical anchor in display pixels.
    pub fn anchor_y_px(&self) -> f64 {
        self.anchor_y_px
    }

    /// Horizontal alignment of the text against the anchor.
    pub fn horizontal_align(&self) -> HorizontalAlign {
        self.horizontal_align
    }

    /// Vertical alignment of the text against the anchor.
    pub fn vertical_align(&self) -> VerticalAlign {
        self.vertical_align
    }

    /// Rotation of the text about its anchor, in degrees; `0` on this slice.
    pub fn rotation_degrees(&self) -> f64 {
        self.rotation_degrees
    }

    /// Whether the offset text enters the draw list.
    ///
    /// A slot with content is visible in this slice; the flag exists so a
    /// later visibility decision never changes the output type.
    pub fn visible(&self) -> bool {
        self.visible
    }
}

/// Stable identity of one tick, safe to hash across frames.
///
/// The identity is `(axis, step identity, grid index, canonical value bits)`.
/// Positive finite step: `grid_index` is `round(value / step)` converted to
/// `i64` with saturation, so a tick keeps its index while the step is
/// unchanged, wherever the view pans. A value beyond the `i64` grid saturates
/// to an extreme index and sets `degraded`, falling back to a value-only
/// identity that stays correct for equal values even across pans. Unknown
/// step (`0`) is the explicit value-only mode. Two ticks with the same key
/// are the same tick, no matter which frame or which array position they
/// appear at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TickKey {
    /// Whose tick this is; an x tick never collides with a y tick.
    axis: AxisName,
    /// `value / step` rounded and saturated; `0` when the step is unknown.
    grid_index: i64,
    /// Raw bits of the step the index was quantized against, `0` when
    /// unknown. The step identity enters the key so two different grids that
    /// happen to give the same index stay distinct ticks.
    step_identity: u64,
    /// Canonical raw bits of the logical value: `-0.0` normalized to `0.0`.
    value_bits_canonical: u64,
    /// Whether the grid index saturated and the key is value-only.
    degraded: bool,
}

impl TickKey {
    /// Build the identity of one located tick.
    ///
    /// `step` comes from the tick-step hint; `0` or non-positive yields the
    /// documented value-only identity.
    pub fn new(axis: AxisName, value: f64, step: f64) -> Self {
        debug_assert!(
            value.is_finite(),
            "non-finite tick values are rejected at the request boundary"
        );
        let value_bits_canonical = canonical_bits(value);
        let (grid_index, step_identity, degraded) = if step.is_finite() && step > 0.0 {
            let scaled = value / step;
            let rounded = scaled.round();
            if rounded >= i64::MIN as f64 && rounded <= i64::MAX as f64 && rounded.is_finite() {
                (rounded as i64, step.to_bits(), false)
            } else {
                (0, 0, true)
            }
        } else {
            (0, 0, false)
        };
        Self {
            axis,
            grid_index,
            step_identity,
            value_bits_canonical,
            degraded,
        }
    }

    /// Whose tick this is.
    pub fn axis(self) -> AxisName {
        self.axis
    }

    /// Logical tick location in data space.
    pub fn value(self) -> f64 {
        f64::from_bits(self.value_bits_canonical)
    }

    /// Quantized position on the step grid, or `0` in value-only mode.
    pub fn grid_index(self) -> i64 {
        self.grid_index
    }

    /// Step the index was quantized against, `0` in value-only mode.
    pub fn step(self) -> f64 {
        f64::from_bits(self.step_identity)
    }

    /// Whether the index saturated and the key fell back to value-only.
    pub fn degraded(self) -> bool {
        self.degraded
    }
}

/// Canonical IEEE-754 bits of a finite value: `-0.0` folds into `0.0`.
fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0f64.to_bits()
    } else {
        value.to_bits()
    }
}

/// Visibility of a tick's geometry, independent of its label.
///
/// A tick with hidden geometry draws no tick mark; the label can still be
/// visible (for example a density reduction can drop a mark but keep a
/// label), so the two flags are never merged into one boolean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TickVisibility {
    geometry_visible: bool,
    label_visible: bool,
    reason: Option<HideReason>,
}

impl TickVisibility {
    /// All-visible tick.
    pub const VISIBLE: Self = Self {
        geometry_visible: true,
        label_visible: true,
        reason: None,
    };

    /// Build an explicit decision pair.
    pub fn new(geometry_visible: bool, label_visible: bool, reason: Option<HideReason>) -> Self {
        Self {
            geometry_visible,
            label_visible,
            reason,
        }
    }

    /// Whether the tick mark segment is drawn.
    pub fn geometry_visible(self) -> bool {
        self.geometry_visible
    }

    /// Whether the label enters the text draw list.
    pub fn label_visible(self) -> bool {
        self.label_visible
    }

    /// Why the label was hidden, if it was.
    pub fn label_hidden_reason(self) -> Option<HideReason> {
        self.reason
    }
}

/// One fully placed tick of the product output.
#[derive(Debug, Clone, PartialEq)]
pub struct LaidOutTick {
    identity: TickKey,
    label: String,
    segment: Option<DisplaySegment>,
    label_anchor: DisplayPoint,
    label_box: super::layout::collision::LabelBox,
    horizontal_align: HorizontalAlign,
    vertical_align: VerticalAlign,
    rotation_degrees: f64,
    clip: Option<AxesRect>,
    visibility: TickVisibility,
}

impl LaidOutTick {
    /// Assemble one placed tick.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        identity: TickKey,
        label: String,
        segment: Option<DisplaySegment>,
        label_anchor: DisplayPoint,
        label_box: super::layout::collision::LabelBox,
        horizontal_align: HorizontalAlign,
        vertical_align: VerticalAlign,
        rotation_degrees: f64,
        clip: Option<AxesRect>,
        visibility: TickVisibility,
    ) -> Self {
        Self {
            identity,
            label,
            segment,
            label_anchor,
            label_box,
            horizontal_align,
            vertical_align,
            rotation_degrees,
            clip,
            visibility,
        }
    }

    /// Stable identity of this tick.
    pub fn identity(&self) -> TickKey {
        self.identity
    }

    /// Formatter output for the tick's value.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Tick mark segment, present exactly when the geometry is visible.
    pub fn segment(&self) -> Option<DisplaySegment> {
        self.segment
    }

    /// Baseline anchor of the label in PlotQ display pixels.
    ///
    /// Use this point together with [`Self::horizontal_align`] and
    /// [`Self::vertical_align`]. The ink box remains available for collision
    /// and clipping, but cannot recover the baseline after font bearing has
    /// been applied.
    pub fn label_anchor(&self) -> DisplayPoint {
        self.label_anchor
    }

    /// Ink box of the label in display pixels.
    pub fn label_box(&self) -> super::layout::collision::LabelBox {
        self.label_box
    }

    /// Horizontal alignment of the label against its anchor.
    pub fn horizontal_align(&self) -> HorizontalAlign {
        self.horizontal_align
    }

    /// Vertical alignment of the label against its anchor.
    pub fn vertical_align(&self) -> VerticalAlign {
        self.vertical_align
    }

    /// Label rotation in degrees, `0` for unrotated labels.
    pub fn rotation_degrees(&self) -> f64 {
        self.rotation_degrees
    }

    /// Clip rectangle the label must be clipped to, if any.
    ///
    /// Tick labels are clipped to the canvas in this slice; the plot rectangle
    /// clip for labels is deliberately absent because tick labels live
    /// outside the plot area by construction.
    pub fn clip(&self) -> Option<AxesRect> {
        self.clip
    }

    /// Geometry and label visibility decisions.
    pub fn visibility(&self) -> TickVisibility {
        self.visibility
    }

    /// Whether this tick contributes to the label draw list.
    pub fn in_label_draw_list(&self) -> bool {
        self.visibility.label_visible() && !self.label.is_empty()
    }
}

/// One axis of the product output.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartAxisLayout {
    axis: AxisName,
    ticks: Vec<LaidOutTick>,
    offset_text_slot: Option<OffsetTextSlot>,
    y_label_side: YLabelSide,
    axis_name_slot: AxisNameSlot,
}

impl ChartAxisLayout {
    /// Assemble one axis.
    pub(crate) fn new(
        axis: AxisName,
        ticks: Vec<LaidOutTick>,
        offset_text_slot: Option<OffsetTextSlot>,
        y_label_side: YLabelSide,
        axis_name_slot: AxisNameSlot,
    ) -> Self {
        Self {
            axis,
            ticks,
            offset_text_slot,
            y_label_side,
            axis_name_slot,
        }
    }

    /// Which axis this is.
    pub fn axis(&self) -> AxisName {
        self.axis
    }

    /// Placed ticks in ascending data order.
    pub fn ticks(&self) -> &[LaidOutTick] {
        &self.ticks
    }

    /// Only the ticks whose labels enter the draw list.
    ///
    /// Hidden labels keep their stable identities in [`Self::ticks`] but are
    /// absent here, so a text consumer never re-checks visibility.
    pub fn drawable_ticks(&self) -> impl Iterator<Item = &LaidOutTick> {
        self.ticks.iter().filter(|tick| tick.in_label_draw_list())
    }

    /// Layout slot of this axis's formatter offset text, if the formatter
    /// emitted one.
    ///
    /// `None` means the formatter produced no offset for this axis. An empty
    /// text is never published: the slot exists exactly when there is
    /// content, and the anchor is final-rect geometry the renderer consumes
    /// without re-running layout math.
    pub fn offset_text_slot(&self) -> Option<&OffsetTextSlot> {
        self.offset_text_slot.as_ref()
    }

    /// Which vertical spine the y labels hang from; `Left` for an x axis.
    pub fn y_label_side(&self) -> YLabelSide {
        self.y_label_side
    }

    /// Layout slot of this axis's name.
    pub fn axis_name_slot(&self) -> &AxisNameSlot {
        &self.axis_name_slot
    }
}

/// Complete device-independent axis product output of one two-dimensional
/// chart.
///
/// Every field is display-space data a renderer can consume directly: "what
/// to draw and where". Glyph shaping, atlas placement, GPU buffers and color
/// blending belong to later stages and are absent here.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartLayout {
    plot_rect: (f64, f64, f64, f64),
    spines: Spines,
    spine_visibility: [bool; 4],
    x_axis: ChartAxisLayout,
    y_axis: ChartAxisLayout,
    title_slot: TitleSlot,
    solve_revision: u64,
    layout_revisions: StateRevisions,
    layout_revisions_y: StateRevisions,
}

impl ChartLayout {
    /// Assemble the product output.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        plot_rect: (f64, f64, f64, f64),
        spines: Spines,
        spine_visibility: [bool; 4],
        x_axis: ChartAxisLayout,
        y_axis: ChartAxisLayout,
        title_slot: TitleSlot,
        solve_revision: u64,
        layout_revisions: StateRevisions,
        layout_revisions_y: StateRevisions,
    ) -> Self {
        Self {
            plot_rect,
            spines,
            spine_visibility,
            x_axis,
            y_axis,
            title_slot,
            solve_revision,
            layout_revisions,
            layout_revisions_y,
        }
    }

    /// Final plot rectangle as `(left, bottom, width, height)`.
    pub fn plot_rect(&self) -> (f64, f64, f64, f64) {
        self.plot_rect
    }

    /// Final plot rectangle as an [`AxesRect`], when the extents stay valid.
    pub fn plot_axes_rect(&self) -> Option<AxesRect> {
        AxesRect::new(
            self.plot_rect.0,
            self.plot_rect.1,
            self.plot_rect.2,
            self.plot_rect.3,
        )
        .ok()
    }

    /// The four spine segments.
    pub fn spines(&self) -> Spines {
        self.spines
    }

    /// Whether each spine is drawn, in bottom/top/left/right order.
    ///
    /// The entry of one spine is found through its position in that fixed
    /// order; all four stay visible in this slice, and the flags exist so a
    /// later per-side toggle never changes the output type.
    pub fn spine_visibility(&self) -> [bool; 4] {
        self.spine_visibility
    }

    /// Visibility of one named spine side.
    pub fn spine_visible(&self, side: SpineSide) -> bool {
        let index = match side {
            SpineSide::Bottom => 0,
            SpineSide::Top => 1,
            SpineSide::Left => 2,
            SpineSide::Right => 3,
        };
        self.spine_visibility[index]
    }

    /// Solved x axis product.
    pub fn x_axis(&self) -> &ChartAxisLayout {
        &self.x_axis
    }

    /// Solved y axis product.
    pub fn y_axis(&self) -> &ChartAxisLayout {
        &self.y_axis
    }

    /// Layout slot of the chart title.
    pub fn title_slot(&self) -> &TitleSlot {
        &self.title_slot
    }

    /// Monotonic solve revision.
    ///
    /// Bumps on any recomputation of ticks, labels, placements or visibility
    /// of either axis. Never bumps for a color change or a curve-data change
    /// under a fixed view, because neither can reach the layout keys.
    pub fn solve_revision(&self) -> u64 {
        self.solve_revision
    }

    /// Per-state layout revisions of the x axis.
    pub fn x_revisions(&self) -> StateRevisions {
        self.layout_revisions
    }

    /// Per-state layout revisions of the y axis.
    pub fn y_revisions(&self) -> StateRevisions {
        self.layout_revisions_y
    }

    /// Labels that enter the text draw list, in axis order.
    pub fn label_draw_count(&self) -> usize {
        self.x_axis.drawable_ticks().count() + self.y_axis.drawable_ticks().count()
    }
}
