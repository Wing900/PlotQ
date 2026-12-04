//! Four-side margins, rotated ink boxes and the shrunk plot rectangle.
//!
//! The margin of one side is the space the axis furniture needs outside the
//! plot rectangle: tick mark length, label pad, the rotated label ink box, the
//! axis name and, for the bottom and left sides, the formatter offset text.
//!
//! # Rotation convention
//!
//! A label rotates about its anchor, counter-clockwise, in PlotQ display space
//! (bottom-left origin, `+Y` up). The anchor is the point the axes placement
//! already produces: `(center, top)` for x labels and `(right, center_baseline)`
//! for y labels. Rotation happens about that anchor, so the rotated ink box is
//! the anchor-relative ink box rotated by the angle.
//!
//! # Monotonic growth
//!
//! Within one convergence cycle a side's margin only grows. [`Margins::max_with`]
//! is the only way two rounds combine, and it takes the component-wise maximum,
//! so a later round can never shrink a margin that an earlier round needed.
//! Shrinking is allowed only between cycles, when the caller starts a fresh
//! cycle from a new key.

use super::measure::LabelMetrics;

/// Which side of the plot rectangle a margin belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Below the plot rectangle: x tick labels, x axis name, offset text.
    Bottom,
    /// Above the plot rectangle: title and top axis name.
    Top,
    /// Left of the plot rectangle: y tick labels, y axis name.
    Left,
    /// Right of the plot rectangle: right axis name.
    Right,
}

impl Side {
    /// All four sides in a fixed order.
    pub const ALL: [Self; 4] = [Self::Bottom, Self::Top, Self::Left, Self::Right];

    /// Stable lowercase name for counters and evidence.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Index into a `[f64; 4]` margin array.
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Bottom => 0,
            Self::Top => 1,
            Self::Left => 2,
            Self::Right => 3,
        }
    }
}

/// Four-side margins in physical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Margins {
    values: [f64; 4],
}

impl Margins {
    /// Margins from four non-negative lengths.
    pub fn new(bottom: f64, top: f64, left: f64, right: f64) -> Self {
        let mut margins = Self::default();
        for (side, value) in [
            (Side::Bottom, bottom),
            (Side::Top, top),
            (Side::Left, left),
            (Side::Right, right),
        ] {
            margins.set(side, value);
        }
        margins
    }

    /// Margin of one side in physical pixels, never negative.
    pub fn get(self, side: Side) -> f64 {
        self.values[side.index()]
    }

    /// Raise one side to at least `value`.
    ///
    /// Public because round work implementations report the margins they
    /// require per side.
    pub fn set(&mut self, side: Side, value: f64) {
        let slot = &mut self.values[side.index()];
        *slot = value.max(0.0).max(*slot);
    }

    /// Component-wise maximum of two margin sets.
    ///
    /// This is the only combination allowed inside one convergence cycle: it
    /// makes "margins only grow" a property of the type rather than a rule the
    /// loop has to remember.
    pub fn max_with(self, other: Self) -> Self {
        let mut result = self;
        for side in Side::ALL {
            result.set(side, other.get(side));
        }
        result
    }

    /// Whether every side is within `tolerance_px` of `other`.
    pub fn is_close(self, other: Self, tolerance_px: f64) -> bool {
        Side::ALL
            .iter()
            .all(|side| (self.get(*side) - other.get(*side)).abs() < tolerance_px)
    }

    /// Largest single-side change between two margin sets.
    pub fn max_delta(self, other: Self) -> f64 {
        Side::ALL
            .iter()
            .map(|side| (self.get(*side) - other.get(*side)).abs())
            .fold(0.0, f64::max)
    }
}

/// Axis-aligned box in PlotQ display pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box2 {
    /// Left edge.
    pub min_x: f64,
    /// Bottom edge.
    pub min_y: f64,
    /// Right edge.
    pub max_x: f64,
    /// Top edge.
    pub max_y: f64,
}

impl Box2 {
    /// Box from its four edges.
    pub fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    /// Width in pixels, never negative.
    pub fn width(self) -> f64 {
        (self.max_x - self.min_x).max(0.0)
    }

    /// Height in pixels, never negative.
    pub fn height(self) -> f64 {
        (self.max_y - self.min_y).max(0.0)
    }
}

/// Rotate a baseline-relative ink box about its anchor.
///
/// `ink` is the label's ink relative to its pen origin, in PlotQ orientation.
/// `anchor_x` / `anchor_y` are the ink box's position relative to the anchor
/// the label rotates about. The result is the axis-aligned bounding box of the
/// rotated rectangle, which is what a margin needs.
///
/// `quarter_turns` is the exact quarter-turn count (`0..=3`) and
/// `degrees` the exact angle; the quarter-turn count decides the fast path so
/// 0° and 90° are bit-exact instead of relying on `cos(pi/2) == 0`.
pub fn rotated_ink_box(
    metrics: LabelMetrics,
    anchor_x: f64,
    anchor_y: f64,
    quarter_turns: u8,
    degrees: f64,
) -> Box2 {
    let ink = metrics.ink_or_empty();
    let corners = [
        (ink.min_x, ink.min_y),
        (ink.min_x, ink.max_y),
        (ink.max_x, ink.min_y),
        (ink.max_x, ink.max_y),
    ];

    if quarter_turns.is_multiple_of(4) && degrees == 0.0 {
        return Box2::new(
            anchor_x + ink.min_x,
            anchor_y + ink.min_y,
            anchor_x + ink.max_x,
            anchor_y + ink.max_y,
        );
    }

    let (sin, cos) = if degrees == 0.0 {
        match quarter_turns % 4 {
            0 => (0.0, 1.0),
            1 => (1.0, 0.0),
            2 => (0.0, -1.0),
            _ => (-1.0, 0.0),
        }
    } else {
        let radians = degrees.to_radians();
        (radians.sin(), radians.cos())
    };

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (x, y) in corners {
        let px = anchor_x + x * cos - y * sin;
        let py = anchor_y + x * sin + y * cos;
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }
    Box2::new(min_x, min_y, max_x, max_y)
}

/// Inputs of one margin computation for one axis.
#[derive(Debug, Clone, Copy)]
pub struct MarginInputs {
    /// Tick mark length in physical pixels.
    pub tick_length_px: f64,
    /// Label pad in physical pixels, before the outward tick length is added.
    pub tick_pad_px: f64,
    /// Fraction of the tick length placed outside the plot rectangle.
    pub outward_fraction: f64,
    /// Label rotation in quarter turns.
    pub quarter_turns: u8,
    /// Exact label rotation in degrees.
    pub rotation_degrees: f64,
    /// Line height of the axis name text, or zero when there is no name.
    pub axis_name_height_px: f64,
    /// Gap between the tick labels and the axis name, in pixels.
    pub axis_name_pad_px: f64,
    /// Line height of the title text, or zero when there is no title.
    pub title_height_px: f64,
    /// Gap between the plot rectangle and the title, in pixels.
    pub title_pad_px: f64,
    /// Line height of the formatter offset text, or zero when there is none.
    pub offset_text_height_px: f64,
    /// Gap between the offset text and the tick labels, in pixels.
    pub offset_text_pad_px: f64,
}

impl MarginInputs {
    /// Base distance from the plot edge to the label anchor.
    pub fn anchor_offset_px(self) -> f64 {
        self.tick_pad_px + self.tick_length_px * self.outward_fraction
    }
}

/// Margin one side needs for a single label.
///
/// `label_extent_px` is the label's extent perpendicular to the spine after
/// rotation: the ink height for a horizontal x label, the ink width for a
/// horizontal y label, and the swapped value at 90°.
pub fn side_margin_for_label(inputs: MarginInputs, label_extent_px: f64) -> f64 {
    let mut margin = inputs.anchor_offset_px() + label_extent_px;
    if inputs.offset_text_height_px > 0.0 {
        margin += inputs.offset_text_pad_px + inputs.offset_text_height_px;
    }
    if inputs.axis_name_height_px > 0.0 {
        margin += inputs.axis_name_pad_px + inputs.axis_name_height_px;
    }
    margin
}

/// Margin the title side needs.
pub fn side_margin_for_title(inputs: MarginInputs) -> f64 {
    if inputs.title_height_px > 0.0 {
        inputs.title_pad_px + inputs.title_height_px
    } else {
        0.0
    }
}

/// Shrink an available rectangle by four margins.
///
/// Returns `None` when the margins leave no positive area. The caller treats
/// that as a deterministic degradation trigger: it lowers tick density rather
/// than producing an invalid rectangle.
pub fn shrink(available: (f64, f64, f64, f64), margins: Margins) -> Option<(f64, f64, f64, f64)> {
    let (left, bottom, width, height) = available;
    let new_left = left + margins.get(Side::Left);
    let new_bottom = bottom + margins.get(Side::Bottom);
    let new_width = width - margins.get(Side::Left) - margins.get(Side::Right);
    let new_height = height - margins.get(Side::Bottom) - margins.get(Side::Top);
    if new_width <= 0.0 || new_height <= 0.0 || !new_width.is_finite() || !new_height.is_finite() {
        return None;
    }
    if !new_left.is_finite() || !new_bottom.is_finite() {
        return None;
    }
    Some((new_left, new_bottom, new_width, new_height))
}
