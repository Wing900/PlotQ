//! Production round work: the real locator, formatter and axis placement.
//!
//! This adapter is what connects [`super::convergence::RoundWork`] to the
//! existing C05 machinery. It owns no algorithm of its own:
//!
//! - tick values come from [`crate::solve::MaxNLocator`],
//! - label strings and the offset text come from
//!   [`crate::solve::ScalarFormatter`],
//! - tick marks, label anchors and alignments come from
//!   [`super::super::placement::tick_geometry`].
//!
//! Its only job is to translate those outputs into the layout's vocabulary:
//! a label box in PlotQ display pixels plus the margin that box needs.
//!
//! ```text
//! PreparedAxis + AxisRange + AxesRect
//!        ↓  locate   MaxNLocator
//!        ↓  format   ScalarFormatter
//!        ↓  place    placement::tick_geometry + LabelMeasurer
//!   Vec<LabelBox> + Margins
//! ```
//!
//! # Label box construction
//!
//! A label anchor from `tick_geometry` is a point plus an alignment pair. The
//! layout needs a rectangle, so this module turns the alignment into an offset
//! from the anchor to the ink box:
//!
//! - horizontal `Center` shifts by `-width/2`, `Right` by `-width`, `Left` by 0;
//! - vertical `Top` shifts by `-height`, `Center`/`CenterBaseline` by
//!   `-height/2`, `Baseline` by `-ascent`, `Bottom` by 0.
//!
//! The offset is computed in PlotQ display space (`+Y` up), so "top" means
//! upward.
//!
//! # What this module does not do
//!
//! It never reshapes text, never creates a font system and never touches the
//! renderer. Measurement is delegated to the [`LabelMeasurer`] the caller
//! supplies.

use std::sync::Arc;

use super::super::display::DisplaySegment;
use super::super::request::PreparedAxis;
use super::super::solution::{HorizontalAlign, VerticalAlign};
use super::super::{AxesRect, AxisName, DisplayPoint, TickDirection, YLabelSide};
use super::collision::LabelBox;
use super::convergence::RoundWork;
use super::margins::{self, Box2, MarginInputs, Margins, Side};
use super::measure::{LabelMeasurer, MeasureError};
use crate::solve::{AxisRange, MaxNLocator, ScalarFormatter};

/// Line-height multiplier of the axis name and title relative to the tick
/// label size.
///
/// Matplotlib's default axis label and title sizes are larger than the tick
/// label size. The layout only needs the line box, so a fixed multiplier keeps
/// the arithmetic explicit instead of reading rcParams.
pub const AXIS_NAME_LINE_SCALE: f64 = 1.2;

/// Gap between the tick labels and the axis name, in physical pixels.
pub const AXIS_NAME_PAD_PX: f64 = 4.0;

/// Gap between the plot rectangle and the title, in physical pixels.
pub const TITLE_PAD_PX: f64 = 6.0;

/// Gap between the offset text and the tick labels, in physical pixels.
pub const OFFSET_TEXT_PAD_PX: f64 = 2.0;

/// Axis furniture that is not a tick label.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AxisText {
    /// Axis name text, empty when the axis has no name.
    pub axis_name: Arc<str>,
    /// Title text, empty when the axes has no title.
    pub title: Arc<str>,
}

/// One axis, solved through the real locator, formatter and placement.
pub struct AxisRoundWork {
    axis: AxisName,
    config: PreparedAxis,
    limits: AxisRange,
    available: (f64, f64, f64, f64),
    canvas: (u32, u32),
    text: AxisText,
    quarter_turns: u8,
    rotation_degrees: f64,
    y_label_side: super::super::YLabelSide,
    located: Vec<f64>,
    labels: Vec<String>,
    offset_text: String,
    offset_height_px: f64,
    axis_name_height_px: f64,
    title_height_px: f64,
    label_boxes: Vec<LabelBox>,
    label_anchors: Vec<DisplayPoint>,
    tick_segments: Vec<DisplaySegment>,
}

impl AxisRoundWork {
    /// Build round work for one axis.
    ///
    /// `available` is the rectangle the axes may occupy before margins; the
    /// layout shrinks it and reports the result as the plot rectangle.
    pub(crate) fn new(
        axis: AxisName,
        config: PreparedAxis,
        limits: AxisRange,
        available: AxesRect,
        canvas: (u32, u32),
    ) -> Self {
        Self {
            axis,
            config,
            limits,
            available: (
                available.left_px(),
                available.bottom_px(),
                available.width_px(),
                available.height_px(),
            ),
            canvas,
            text: AxisText::default(),
            quarter_turns: 0,
            rotation_degrees: 0.0,
            y_label_side: super::super::YLabelSide::Left,
            located: Vec::new(),
            labels: Vec::new(),
            offset_text: String::new(),
            offset_height_px: 0.0,
            axis_name_height_px: 0.0,
            title_height_px: 0.0,
            label_boxes: Vec::new(),
            label_anchors: Vec::new(),
            tick_segments: Vec::new(),
        }
    }

    /// Build round work for one axis of a validated request.
    ///
    /// This is the public entry: the request already converted points to
    /// pixels and validated every style length, so the layout never repeats
    /// that work.
    pub fn from_request(request: &super::super::AxesRequest, axis: AxisName) -> Self {
        let (config, limits) = match axis {
            AxisName::X => (request.x_axis(), request.x_limits()),
            AxisName::Y => (request.y_axis(), request.y_limits()),
        };
        let canvas = request.canvas();
        Self::new(
            axis,
            config,
            limits,
            request.axes_rect(),
            (canvas.width_px(), canvas.height_px()),
        )
    }

    /// Label boxes from the most recent placement round.
    ///
    /// Each box is the ink extent of one label in PlotQ display pixels, in the
    /// same order as [`Self::labels`]. It serves collision and clipping. Text
    /// placement consumes [`Self::label_anchors`] because an ink box cannot
    /// recover the font baseline and bearing.
    pub fn label_boxes(&self) -> &[LabelBox] {
        &self.label_boxes
    }

    /// Baseline anchors from the most recent placement round.
    ///
    /// The anchors remain in PlotQ display space and align one-to-one with
    /// [`Self::labels`], [`Self::label_boxes`] and [`Self::tick_segments`].
    /// A text consumer must use this point plus the reported alignment;
    /// reconstructing a baseline from the ink box loses font bearing data.
    pub fn label_anchors(&self) -> &[DisplayPoint] {
        &self.label_anchors
    }

    /// Build the layout key that matches this round work exactly.
    ///
    /// Every field the round work reads is copied here, so a caller cannot
    /// forget one and get a stale cache hit. If a new input is added to the
    /// round work, it must be added here too; the two live side by side on
    /// purpose.
    pub fn layout_key(&self) -> super::state::LayoutKey {
        let mut key = super::state::LayoutKey::new(
            match self.axis {
                AxisName::X => 0,
                AxisName::Y => 1,
            },
            self.limits,
        );
        key.canvas_width_px = self.canvas.0;
        key.canvas_height_px = self.canvas.1;
        key.rect_left_bits = self.available.0.to_bits();
        key.rect_bottom_bits = self.available.1.to_bits();
        key.rect_width_bits = self.available.2.to_bits();
        key.rect_height_bits = self.available.3.to_bits();
        key.nbins = self.config.nbins;
        key.tick_length_bits = self.config.tick_length_px.to_bits();
        key.tick_width_bits = self.config.tick_width_px.to_bits();
        key.tick_pad_bits = self.config.tick_pad_px.to_bits();
        key.tick_direction = match self.config.direction {
            TickDirection::Out => 0,
            TickDirection::In => 1,
            TickDirection::InOut => 2,
        };
        key.font_size_px_bits = self.config.label_font_size_px.to_bits();
        key.font_revision = 0;
        key.font_weight = 400;
        key.font_italic = false;
        key.formatter = super::state::FormatterKey {
            unicode_minus: self.config.unicode_minus,
            offset_mode: match self.config.offset_mode {
                crate::solve::OffsetMode::Disabled => 0,
                crate::solve::OffsetMode::Auto => 1,
                crate::solve::OffsetMode::Fixed(_) => 2,
            },
            offset_value_bits: match self.config.offset_mode {
                crate::solve::OffsetMode::Fixed(value) => value.to_bits(),
                crate::solve::OffsetMode::Disabled | crate::solve::OffsetMode::Auto => 0,
            },
            scientific: self.config.scientific,
            power_lower: self.config.power_limits.0,
            power_upper: self.config.power_limits.1,
            offset_threshold: self.config.offset_threshold,
        };
        key.axis_name = Arc::clone(&self.text.axis_name);
        key.title = Arc::clone(&self.text.title);
        key.rotation_quarter_turns = self.quarter_turns;
        key.rotation_degrees_bits = self.rotation_degrees.to_bits();
        key.y_label_side = self.y_label_side.as_tag();
        key
    }

    /// Attach the axis name and title text.
    pub fn with_text(mut self, text: AxisText) -> Self {
        self.text = text;
        self
    }

    /// Attach the label rotation.
    ///
    /// `quarter_turns` is the exact quarter-turn count and `degrees` the exact
    /// angle; both go into the layout key so 90° and 89.9° differ.
    pub fn with_rotation(mut self, quarter_turns: u8, degrees: f64) -> Self {
        self.quarter_turns = quarter_turns;
        self.rotation_degrees = degrees;
        self
    }

    /// Attach the side the y tick labels hang from.
    ///
    /// Only meaningful for a y axis; an x axis keeps its bottom placement.
    pub fn with_y_label_side(mut self, side: super::super::YLabelSide) -> Self {
        self.y_label_side = side;
        self
    }

    /// The side the y tick labels hang from.
    pub fn y_label_side(&self) -> super::super::YLabelSide {
        self.y_label_side
    }

    /// The axis this work solves.
    pub fn axis(&self) -> AxisName {
        self.axis
    }

    /// Apply the shared linear-axis visible interval rule to one tick.
    pub fn contains_tick(&self, value: f64) -> bool {
        let (low, high) = self.limits.sorted();
        let tolerance = (high - low) * 1e-10;
        value >= low - tolerance && value <= high + tolerance
    }

    /// Located tick values from the last round.
    pub fn located(&self) -> &[f64] {
        &self.located
    }

    /// Label strings from the last round.
    pub fn labels(&self) -> &[String] {
        &self.labels
    }

    /// Offset or scientific-notation text from the last round.
    pub fn offset_text(&self) -> &str {
        &self.offset_text
    }

    /// Tick mark segments from the most recent placement round.
    ///
    /// Same order as [`Self::label_boxes`]; a consumer that draws marks and
    /// labels together never re-runs the placement math.
    pub fn tick_segments(&self) -> &[DisplaySegment] {
        &self.tick_segments
    }

    /// Horizontal alignment every label of this axis uses.
    pub fn horizontal_align(&self) -> HorizontalAlign {
        match self.axis {
            AxisName::X => HorizontalAlign::Center,
            AxisName::Y => match self.y_label_side {
                YLabelSide::Left => HorizontalAlign::Right,
                YLabelSide::Right => HorizontalAlign::Left,
            },
        }
    }

    /// Vertical alignment every label of this axis uses.
    pub fn vertical_align(&self) -> VerticalAlign {
        match self.axis {
            AxisName::X => VerticalAlign::Top,
            AxisName::Y => VerticalAlign::CenterBaseline,
        }
    }

    /// Measured line height of the axis name from the last round, or zero.
    pub fn axis_name_height_px(&self) -> f64 {
        self.axis_name_height_px
    }

    /// Measured line height of the title from the last round, or zero.
    pub fn title_height_px(&self) -> f64 {
        self.title_height_px
    }

    /// Margin inputs for this axis, with the measured text heights filled in.
    fn margin_inputs(&self) -> MarginInputs {
        MarginInputs {
            tick_length_px: self.config.tick_length_px,
            tick_pad_px: self.config.tick_pad_px,
            outward_fraction: self.config.direction.outward_fraction(),
            quarter_turns: self.quarter_turns,
            rotation_degrees: self.rotation_degrees,
            axis_name_height_px: self.axis_name_height_px,
            axis_name_pad_px: AXIS_NAME_PAD_PX,
            title_height_px: self.title_height_px,
            title_pad_px: TITLE_PAD_PX,
            offset_text_height_px: self.offset_height_px,
            offset_text_pad_px: OFFSET_TEXT_PAD_PX,
        }
    }

    /// Which side of the plot rectangle this axis grows.
    fn label_side(&self) -> Side {
        match self.axis {
            AxisName::X => Side::Bottom,
            AxisName::Y => match self.y_label_side {
                super::super::YLabelSide::Left => Side::Left,
                super::super::YLabelSide::Right => Side::Right,
            },
        }
    }
}

impl RoundWork for AxisRoundWork {
    fn locate(
        &mut self,
        _round: u32,
        _plot_rect: (f64, f64, f64, f64),
    ) -> Result<Vec<f64>, MeasureError> {
        let locator = MaxNLocator::new(self.config.nbins).map_err(|error| {
            MeasureError::measure(format!(
                "locator rejected nbins {}: {error}",
                self.config.nbins
            ))
        })?;
        let values = locator
            .tick_values(self.limits)
            .map_err(|error| MeasureError::measure(format!("locator failed: {error}")))?;
        self.located = values.clone();
        Ok(values)
    }

    fn format(&mut self, _round: u32, values: &[f64]) -> Result<(Vec<String>, f64), MeasureError> {
        // The convergence loop may reduce the located set before formatting,
        // so the values that reach this call are the ones the labels will
        // correspond to. Keep the pair consistent: labels, boxes and segments
        // all index this sequence.
        self.located = values.to_vec();
        let mut formatter = ScalarFormatter::new();
        formatter
            .set_use_offset(self.config.offset_mode)
            .map_err(|error| {
                MeasureError::measure(format!("formatter rejected offset mode: {error}"))
            })?;
        formatter.set_scientific(self.config.scientific);
        formatter.set_power_limits(self.config.power_limits);
        formatter.set_offset_threshold(self.config.offset_threshold);
        formatter.set_unicode_minus(self.config.unicode_minus);
        let formatted = formatter
            .format(values, self.limits)
            .map_err(|error| MeasureError::measure(format!("formatter failed: {error}")))?;

        self.labels = formatted.labels().to_vec();
        self.offset_text = formatted.offset().to_owned();
        Ok((self.labels.clone(), self.offset_height_px))
    }

    fn place(
        &mut self,
        _round: u32,
        plot_rect: (f64, f64, f64, f64),
        values: &[f64],
        labels: &[String],
        measurer: &mut dyn LabelMeasurer,
    ) -> Result<(Vec<LabelBox>, Margins), MeasureError> {
        let (left, bottom, width, height) = plot_rect;
        let rect = AxesRect::new(left, bottom, width, height).map_err(|error| {
            MeasureError::measure(format!("layout produced an invalid plot rect: {error}"))
        })?;
        // `tick_geometry` maps one data coordinate at a time. The axis under
        // layout supplies its own limits on its own component; the other
        // component only needs a finite nonzero range because its mapped value
        // is never read.
        let own = [self.limits.min(), self.limits.max()];
        let other = [0.0, 1.0];
        let (x_range, y_range) = match self.axis {
            AxisName::X => (own, other),
            AxisName::Y => (other, own),
        };
        let transform = crate::solve::LinearTransform::new(x_range, y_range, [width, height])
            .map_err(|error| MeasureError::measure(format!("layout transform failed: {error}")))?;

        let mut boxes = Vec::with_capacity(values.len());
        let mut anchors = Vec::with_capacity(values.len());
        let mut segments = Vec::with_capacity(values.len());
        let mut widest_ink = 0.0_f64;
        let mut tallest_ink = 0.0_f64;
        let mut line_height = 0.0_f64;

        for (value, label) in values.iter().zip(labels) {
            let metrics = measurer.measure_label(label)?;
            widest_ink = widest_ink.max(metrics.ink_width());
            tallest_ink = tallest_ink.max(metrics.ink_height());
            line_height = line_height.max(metrics.line_height_px);

            let geometry = super::super::placement::tick_geometry_side(
                self.axis,
                self.y_label_side,
                rect,
                transform,
                *value,
                self.config.tick_length_px,
                self.config.tick_pad_px,
                self.config.direction,
            )
            .map_err(|error| MeasureError::measure(format!("tick placement failed: {error}")))?;

            let anchor = geometry.label_anchor();
            anchors.push(anchor);
            segments.push(geometry.segment());
            let bounds = label_box(
                anchor,
                geometry.horizontal_align(),
                geometry.vertical_align(),
                metrics,
            );
            boxes.push(LabelBox {
                value: *value,
                bounds,
            });
        }

        // The offset text and the axis name are measured once per round: they
        // are single strings, and their line boxes decide the extra margin.
        if !self.offset_text.is_empty() {
            let metrics = measurer.measure_label(&self.offset_text)?;
            self.offset_height_px = metrics.line_height_px;
        } else {
            self.offset_height_px = 0.0;
        }
        self.axis_name_height_px = if self.text.axis_name.is_empty() {
            0.0
        } else {
            let metrics = measurer.measure_label(&self.text.axis_name)?;
            metrics.line_height_px * AXIS_NAME_LINE_SCALE
        };
        self.title_height_px = if self.text.title.is_empty() {
            0.0
        } else {
            let metrics = measurer.measure_label(&self.text.title)?;
            metrics.line_height_px * AXIS_NAME_LINE_SCALE
        };

        let inputs = self.margin_inputs();
        let extent = if self.quarter_turns % 2 == 1 {
            widest_ink.max(line_height)
        } else {
            tallest_ink.max(line_height)
        };

        let mut required = Margins::default();
        required.set(
            self.label_side(),
            margins::side_margin_for_label(inputs, extent),
        );
        if !self.text.title.is_empty() {
            required.set(Side::Top, margins::side_margin_for_title(inputs));
        }
        self.label_boxes = boxes.clone();
        self.label_anchors = anchors;
        self.tick_segments = segments;
        Ok((boxes, required))
    }

    fn available(&self) -> (f64, f64, f64, f64) {
        self.available
    }

    fn view_center(&self) -> f64 {
        (self.limits.min() + self.limits.max()) / 2.0
    }

    fn collision_tolerance_px(&self) -> f64 {
        1.0
    }
}

/// Turn an anchor plus alignment into an ink box in PlotQ display space.
///
/// The anchor is the point `tick_geometry` produced. The ink box is placed so
/// that the alignment pair is honoured: a `(Center, Top)` anchor puts the box
/// centred horizontally and hanging below the anchor.
pub fn label_box(
    anchor: DisplayPoint,
    horizontal: HorizontalAlign,
    vertical: VerticalAlign,
    metrics: super::measure::LabelMetrics,
) -> Box2 {
    let ink = metrics.ink_or_empty();
    let width = ink.width();
    let height = ink.height();

    let dx = match horizontal {
        HorizontalAlign::Left => 0.0,
        HorizontalAlign::Center => -width / 2.0,
        HorizontalAlign::Right => -width,
    };
    let dy = match vertical {
        VerticalAlign::Top => -height,
        VerticalAlign::Center | VerticalAlign::CenterBaseline => -height / 2.0,
        VerticalAlign::Baseline => -metrics.ascent_px,
        VerticalAlign::Bottom => 0.0,
    };

    Box2::new(
        anchor.x_px() + dx,
        anchor.y_px() + dy,
        anchor.x_px() + dx + width,
        anchor.y_px() + dy + height,
    )
}

/// Canvas size and DPI the round work was built for.
///
/// Exposed so the caller can build the matching [`super::state::LayoutKey`]
/// without duplicating the conversion.
pub fn canvas_of(work: &AxisRoundWork) -> (u32, u32) {
    work.canvas
}

/// Outward fraction of a tick direction, re-exported for key construction.
pub fn outward_fraction(direction: TickDirection) -> f64 {
    direction.outward_fraction()
}
