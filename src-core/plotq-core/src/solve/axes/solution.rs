//! Named display primitives produced by one linear Axes assembly.
//!
//! These types carry solved geometry and text only. They hold no device,
//! pipeline or font state, and they never reference wgpu, the line renderer or
//! an experiment schema. Coordinates are `f64` physical pixels in PlotQ display
//! space: bottom-left origin, `+y` up, DPR already applied.
use super::AxisRange;
use super::display::{DisplayPoint, DisplaySegment};

/// One of the four axes spines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpineSide {
    /// Bottom spine.
    Bottom,
    /// Top spine.
    Top,
    /// Left spine.
    Left,
    /// Right spine.
    Right,
}

/// A solved spine segment.
///
/// The first slice keeps every spine on the axes rectangle edge, matching
/// Matplotlib's `Spine.linear_spine` with `position=('outward', 0)`. The first
/// endpoint is the caller's first view endpoint, which always maps to the low
/// display edge of the rectangle; a reversed view therefore keeps the same
/// four corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpineGeometry {
    side: SpineSide,
    segment: DisplaySegment,
}

impl SpineGeometry {
    pub(crate) fn new(side: SpineSide, segment: DisplaySegment) -> Self {
        Self { side, segment }
    }

    /// Which side of the axes rectangle this spine belongs to.
    pub fn side(self) -> SpineSide {
        self.side
    }

    /// Endpoints on the axes rectangle edge.
    pub fn segment(self) -> DisplaySegment {
        self.segment
    }
}

/// All four spines, in fixed rectangle order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spines {
    bottom: SpineGeometry,
    top: SpineGeometry,
    left: SpineGeometry,
    right: SpineGeometry,
}

impl Spines {
    pub(crate) fn new(
        bottom: SpineGeometry,
        top: SpineGeometry,
        left: SpineGeometry,
        right: SpineGeometry,
    ) -> Self {
        Self {
            bottom,
            top,
            left,
            right,
        }
    }

    /// Bottom spine, carrying the x view.
    pub fn bottom(self) -> SpineGeometry {
        self.bottom
    }

    /// Top spine, carrying the x view.
    pub fn top(self) -> SpineGeometry {
        self.top
    }

    /// Left spine, carrying the y view.
    pub fn left(self) -> SpineGeometry {
        self.left
    }

    /// Right spine, carrying the y view.
    pub fn right(self) -> SpineGeometry {
        self.right
    }
}

/// Horizontal text alignment of a tick label anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalAlign {
    /// Text grows to the right of the anchor.
    Left,
    /// Text is centred on the anchor.
    Center,
    /// Text grows to the left of the anchor.
    Right,
}

/// Vertical text alignment of a tick label anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAlign {
    /// The anchor is the top of the text box.
    Top,
    /// The anchor is the vertical centre of the text box.
    Center,
    /// The anchor is the baseline used for vertical centring.
    CenterBaseline,
    /// The anchor is the text baseline.
    Baseline,
    /// The anchor is the bottom of the text box.
    Bottom,
}

/// Display geometry of one drawn major tick.
///
/// `segment` is the tick mark line. Its endpoint order is descriptive only:
/// `out` and `in` start on the spine and end at the outer or inner extreme;
/// `inout` runs from the outer extreme to the inner extreme. Stroke consumers
/// need not preserve the order.
///
/// `label_anchor` is a text positioning point, not a glyph bounding box.
/// Matplotlib's transforms place it at the spine offset by
/// `pad_pt + outward tick length`; glyph metrics are deferred to the text
/// stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickGeometry {
    segment: DisplaySegment,
    label_anchor: DisplayPoint,
    horizontal_align: HorizontalAlign,
    vertical_align: VerticalAlign,
}

impl TickGeometry {
    pub(crate) fn new(
        segment: DisplaySegment,
        label_anchor: DisplayPoint,
        horizontal_align: HorizontalAlign,
        vertical_align: VerticalAlign,
    ) -> Self {
        Self {
            segment,
            label_anchor,
            horizontal_align,
            vertical_align,
        }
    }

    /// Tick mark endpoints in display pixels.
    pub fn segment(self) -> DisplaySegment {
        self.segment
    }

    /// Tick label anchor in display pixels.
    pub fn label_anchor(self) -> DisplayPoint {
        self.label_anchor
    }

    /// Tick label horizontal alignment.
    pub fn horizontal_align(self) -> HorizontalAlign {
        self.horizontal_align
    }

    /// Tick label vertical alignment.
    pub fn vertical_align(self) -> VerticalAlign {
        self.vertical_align
    }
}

/// One located major tick.
///
/// Every location returned by the locator is kept, including locations just
/// outside the view interval. `drawn` reports the official
/// `Axis._update_ticks` visibility rule; a location is never deleted or
/// clamped. Labels for undrawn ticks are still the formatter output and must
/// not be rendered.
#[derive(Debug, Clone, PartialEq)]
pub struct TickSolution {
    value: f64,
    drawn: bool,
    label: String,
    geometry: Option<TickGeometry>,
}

impl TickSolution {
    pub(crate) fn new(
        value: f64,
        drawn: bool,
        label: String,
        geometry: Option<TickGeometry>,
    ) -> Self {
        Self {
            value,
            drawn,
            label,
            geometry,
        }
    }

    /// Tick location in data space.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Whether the official visibility rule keeps this tick.
    pub fn is_drawn(&self) -> bool {
        self.drawn
    }

    /// Formatter output for this location.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Solved display geometry, present exactly when the tick is drawn.
    pub fn geometry(&self) -> Option<TickGeometry> {
        self.geometry
    }
}

/// Physical pixel values resolved from [`super::TickStyle`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedTickStyle {
    length_px: f64,
    width_px: f64,
    pad_px: f64,
    direction: super::TickDirection,
}

impl ResolvedTickStyle {
    pub(crate) fn new(
        length_px: f64,
        width_px: f64,
        pad_px: f64,
        direction: super::TickDirection,
    ) -> Self {
        Self {
            length_px,
            width_px,
            pad_px,
            direction,
        }
    }

    /// Tick mark length in physical pixels.
    pub fn length_px(self) -> f64 {
        self.length_px
    }

    /// Tick mark stroke width in physical pixels.
    pub fn width_px(self) -> f64 {
        self.width_px
    }

    /// Base label pad in physical pixels, before the outward tick length is
    /// added.
    pub fn pad_px(self) -> f64 {
        self.pad_px
    }

    /// Tick direction used for the mark and the label pad.
    pub fn direction(self) -> super::TickDirection {
        self.direction
    }
}

/// Physical pixel values resolved from [`super::LabelStyle`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedLabelStyle {
    font_size_px: f64,
}

impl ResolvedLabelStyle {
    pub(crate) fn new(font_size_px: f64) -> Self {
        Self { font_size_px }
    }

    /// Label font size in physical pixels.
    pub fn font_size_px(self) -> f64 {
        self.font_size_px
    }
}

/// Axis-edge offset text produced by the scalar formatter.
///
/// The text is kept separately from the labels because its final placement is
/// deferred to the text layout stage; this slice only reports what the
/// formatter separated and how many digits the labels use.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetText {
    text: String,
    value: f64,
    order_of_magnitude: i32,
    decimals: usize,
}

impl OffsetText {
    pub(crate) fn new(text: String, value: f64, order_of_magnitude: i32, decimals: usize) -> Self {
        Self {
            text,
            value,
            order_of_magnitude,
            decimals,
        }
    }

    /// Offset or scientific-notation text, possibly empty.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Additive offset removed from each label, or zero.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Power of ten removed from each label, or zero.
    pub fn order_of_magnitude(&self) -> i32 {
        self.order_of_magnitude
    }

    /// Fractional digits used by the labels.
    pub fn decimals(&self) -> usize {
        self.decimals
    }
}

/// Solved ticks, labels and styles of one axis.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisSolution {
    ticks: Vec<TickSolution>,
    offset: OffsetText,
    tick_style: ResolvedTickStyle,
    label_style: ResolvedLabelStyle,
}

impl AxisSolution {
    pub(crate) fn new(
        ticks: Vec<TickSolution>,
        offset: OffsetText,
        tick_style: ResolvedTickStyle,
        label_style: ResolvedLabelStyle,
    ) -> Self {
        Self {
            ticks,
            offset,
            tick_style,
            label_style,
        }
    }

    /// Located major ticks, in ascending data order.
    pub fn ticks(&self) -> &[TickSolution] {
        &self.ticks
    }

    /// Axis-edge offset text.
    pub fn offset(&self) -> &OffsetText {
        &self.offset
    }

    /// Resolved tick mark style in physical pixels.
    pub fn tick_style(&self) -> ResolvedTickStyle {
        self.tick_style
    }

    /// Resolved label style in physical pixels.
    pub fn label_style(&self) -> ResolvedLabelStyle {
        self.label_style
    }
}

/// Complete display-space solution for one linear Axes.
#[derive(Debug, Clone, PartialEq)]
pub struct AxesSolution {
    bbox: super::AxesRect,
    x_limits: AxisRange,
    y_limits: AxisRange,
    spines: Spines,
    x_axis: AxisSolution,
    y_axis: AxisSolution,
}

impl AxesSolution {
    pub(crate) fn new(
        bbox: super::AxesRect,
        x_limits: AxisRange,
        y_limits: AxisRange,
        spines: Spines,
        x_axis: AxisSolution,
        y_axis: AxisSolution,
    ) -> Self {
        Self {
            bbox,
            x_limits,
            y_limits,
            spines,
            x_axis,
            y_axis,
        }
    }

    /// Axes rectangle in display pixels; equal to the validated input
    /// rectangle because this slice performs no autoscaling.
    pub fn bbox(&self) -> super::AxesRect {
        self.bbox
    }

    /// Effective x view interval in data space, in caller order.
    pub fn x_limits(&self) -> AxisRange {
        self.x_limits
    }

    /// Effective y view interval in data space, in caller order.
    pub fn y_limits(&self) -> AxisRange {
        self.y_limits
    }

    /// Four spine segments.
    pub fn spines(&self) -> Spines {
        self.spines
    }

    /// Solved x axis.
    pub fn x_axis(&self) -> &AxisSolution {
        &self.x_axis
    }

    /// Solved y axis.
    pub fn y_axis(&self) -> &AxisSolution {
        &self.y_axis
    }
}
