//! Named inputs for one linear Axes assembly and their boundary validation.
//!
//! This is the only place that converts point-space lengths to physical
//! pixels (`pt * dpi / 72`). Every solver and placement function receives the
//! converted values, so DPI is applied exactly once.
use std::fmt;

use super::{AxesError, AxisRange, OffsetMode};
use crate::solve::MAX_TICKS;
use crate::solve::axis::{MAX_POWER_OF_TEN, MIN_POWER_OF_TEN};

/// Largest offset threshold whose `10^(threshold - 1)` scale exists.
const MAX_OFFSET_THRESHOLD: usize = MAX_POWER_OF_TEN as usize + 1;

/// Which vertical spine the y tick labels hang from.
///
/// The two sides are exact mirrors: same pad mathematics, same tick lengths,
/// opposite horizontal anchor alignment. This is a label-side choice, so it
/// never changes what the locator or formatter produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YLabelSide {
    /// Labels sit left of the left spine, aligned to its right edge.
    Left,
    /// Labels sit right of the right spine, aligned to its left edge.
    Right,
}

impl YLabelSide {
    /// Stable tag stored in incremental layout keys (`0` left, `1` right).
    pub fn as_tag(self) -> u8 {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }
}

/// Render target size in physical pixels plus its resolution scale.
///
/// The DPR is already folded into `dpi`; this type never multiplies it again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Canvas {
    width_px: u32,
    height_px: u32,
    dpi: f64,
}

impl Canvas {
    /// Validate a positive integer canvas and a finite positive DPI.
    ///
    /// # Errors
    ///
    /// Returns [`AxesError::EmptyCanvas`] for a zero dimension and
    /// [`AxesError::InvalidDpi`] for a non-finite or non-positive DPI.
    pub fn new(width_px: u32, height_px: u32, dpi: f64) -> Result<Self, AxesError> {
        if width_px == 0 || height_px == 0 {
            return Err(AxesError::EmptyCanvas);
        }
        if !dpi.is_finite() || dpi <= 0.0 {
            return Err(AxesError::InvalidDpi { dpi });
        }
        Ok(Self {
            width_px,
            height_px,
            dpi,
        })
    }

    /// Canvas width in physical pixels.
    pub fn width_px(self) -> u32 {
        self.width_px
    }

    /// Canvas height in physical pixels.
    pub fn height_px(self) -> u32 {
        self.height_px
    }

    /// Dots per inch, finite and positive.
    pub fn dpi(self) -> f64 {
        self.dpi
    }
}

/// Axes rectangle in PlotQ display space: bottom-left origin, `+y` up, `f64`
/// physical pixels.
///
/// Edges are continuous boundaries, not pixel indices. The rectangle is
/// expressed after layout; this module never autoscales or snaps it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxesRect {
    left_px: f64,
    bottom_px: f64,
    width_px: f64,
    height_px: f64,
}

impl AxesRect {
    /// Validate a finite rectangle with positive extent.
    ///
    /// # Errors
    ///
    /// Returns [`AxesError::InvalidAxesRect`] for a non-finite edge, a
    /// non-positive width or height, or an edge sum that overflows f64.
    pub fn new(
        left_px: f64,
        bottom_px: f64,
        width_px: f64,
        height_px: f64,
    ) -> Result<Self, AxesError> {
        if ![left_px, bottom_px, width_px, height_px]
            .iter()
            .all(|value| value.is_finite())
            || width_px <= 0.0
            || height_px <= 0.0
        {
            return Err(AxesError::InvalidAxesRect);
        }
        if !(left_px + width_px).is_finite() || !(bottom_px + height_px).is_finite() {
            return Err(AxesError::InvalidAxesRect);
        }
        Ok(Self {
            left_px,
            bottom_px,
            width_px,
            height_px,
        })
    }

    /// Left edge in physical pixels.
    pub fn left_px(self) -> f64 {
        self.left_px
    }

    /// Bottom edge in physical pixels.
    pub fn bottom_px(self) -> f64 {
        self.bottom_px
    }

    /// Width in physical pixels, always positive.
    pub fn width_px(self) -> f64 {
        self.width_px
    }

    /// Height in physical pixels, always positive.
    pub fn height_px(self) -> f64 {
        self.height_px
    }

    /// Right edge in physical pixels.
    pub fn right_px(self) -> f64 {
        self.left_px + self.width_px
    }

    /// Top edge in physical pixels.
    pub fn top_px(self) -> f64 {
        self.bottom_px + self.height_px
    }

    fn is_inside(self, canvas: Canvas) -> bool {
        self.left_px >= 0.0
            && self.bottom_px >= 0.0
            && self.right_px() <= f64::from(canvas.width_px)
            && self.top_px() <= f64::from(canvas.height_px)
    }
}

/// Identity of one linear data axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisName {
    /// Horizontal axis along the bottom spine.
    X,
    /// Vertical axis along the left spine.
    Y,
}

impl AxisName {
    /// Lowercase axis name used in error messages.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
        }
    }
}

impl fmt::Display for AxisName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Matplotlib tick direction for major tick marks and the label pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickDirection {
    /// The tick extends out of the axes by its full length.
    Out,
    /// The tick extends into the axes by its full length.
    In,
    /// The tick straddles the spine, half outside and half inside.
    InOut,
}

impl TickDirection {
    /// Fraction of the tick length placed outside the axes rectangle.
    ///
    /// Matches `Tick.get_tick_padding`: `out = 1`, `in = 0`, `inout = 0.5`.
    pub(crate) fn outward_fraction(self) -> f64 {
        match self {
            Self::Out => 1.0,
            Self::In => 0.0,
            Self::InOut => 0.5,
        }
    }
}

/// Point-space geometry of the major tick marks on one axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickStyle {
    /// Tick mark length in points, at or above zero.
    ///
    /// Zero is a supported degenerate tick: the mark segment collapses to a
    /// point on the spine, while the label pad (`pad_pt` plus zero outward
    /// length) still applies. Negative or non-finite values are rejected;
    /// zero is never silently replaced by a default length.
    pub length_pt: f64,
    /// Tick mark stroke width in points, at or above zero.
    pub width_pt: f64,
    /// Distance between the tick mark and the label in points, at or above
    /// zero. Matplotlib adds the outward tick length on top of this value.
    pub pad_pt: f64,
    /// Tick direction shared by the tick mark and the label pad.
    pub direction: TickDirection,
}

/// Point-space text style and scalar-formatter switches of one axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelStyle {
    /// Label font size in points, strictly positive.
    pub font_size_pt: f64,
    /// Emit U+2212 instead of ASCII hyphen-minus in labels.
    ///
    /// Matplotlib's default is `axes.unicode_minus = True`; this field makes
    /// the choice explicit because the formatter never reads rcParams.
    pub unicode_minus: bool,
    /// Additive-offset policy of the shared `ScalarFormatter`.
    pub offset_mode: OffsetMode,
    /// Enable scientific notation selection by the formatter.
    pub scientific: bool,
    /// Inclusive lower and exclusive upper exponent of the scientific range,
    /// forwarded unchanged to `ScalarFormatter::set_power_limits`.
    ///
    /// Both exponents must lie in the shared formatter's representable power
    /// range `-323..=308` and must satisfy `lower <= upper`. Equal nonzero
    /// exponents force that exponent, matching the shared formatter.
    pub power_limits: (i32, i32),
    /// Leading-digit threshold forwarded to
    /// `ScalarFormatter::set_offset_threshold`.
    ///
    /// `0` keeps the formatter's special `0.1` threshold; other values use
    /// `10^(threshold - 1)`, so the supported maximum is `309`. Larger values
    /// would make the formatter silently disable automatic offsets, so the
    /// request rejects them instead.
    pub offset_threshold: usize,
}

/// Complete per-axis configuration for one solve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisConfig {
    /// Maximum bin count handed to the shared `MaxNLocator`, in
    /// `1..=MAX_TICKS`. Callers supply it explicitly; no font or pixel
    /// heuristic runs here.
    pub nbins: usize,
    /// Tick mark geometry in points.
    pub tick: TickStyle,
    /// Tick label style in points.
    pub label: LabelStyle,
}

/// Per-axis values converted to physical pixels and validated once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PreparedAxis {
    pub(crate) nbins: usize,
    pub(crate) direction: TickDirection,
    pub(crate) tick_length_px: f64,
    pub(crate) tick_width_px: f64,
    pub(crate) tick_pad_px: f64,
    pub(crate) label_font_size_px: f64,
    pub(crate) unicode_minus: bool,
    pub(crate) offset_mode: OffsetMode,
    pub(crate) scientific: bool,
    pub(crate) power_limits: (i32, i32),
    pub(crate) offset_threshold: usize,
}

/// Validated input snapshot for one linear Axes assembly.
///
/// Construction validates the canvas, the rectangle placement, both view
/// spans, every style length, the bin counts and the shared formatter's
/// parameters, and converts point-space lengths to physical pixels exactly
/// once. [`super::solve_axes`] performs no further input validation and never
/// applies DPI again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxesRequest {
    canvas: Canvas,
    axes_rect: AxesRect,
    x_limits: AxisRange,
    y_limits: AxisRange,
    x: PreparedAxis,
    y: PreparedAxis,
}

impl AxesRequest {
    /// Validate one complete linear Axes assembly request.
    ///
    /// `x_limits` and `y_limits` keep the caller order and may be reversed.
    /// Their spans must be finite and nonzero.
    ///
    /// # Errors
    ///
    /// - [`AxesError::AxesRectOutsideCanvas`] when the rectangle leaves the
    ///   canvas.
    /// - [`AxesError::DegenerateRange`] for a zero view span.
    /// - [`AxesError::InvalidStyleParameter`] for a negative, non-finite or
    ///   overflowing point length, or a non-positive font size.
    /// - [`AxesError::InvalidFormatterParameter`] for power limits beyond the
    ///   shared formatter's range or with `lower > upper`, and for an offset
    ///   threshold above `309`.
    /// - [`AxesError::Axis`] with `InvalidParameter { name: "nbins" }` for a
    ///   bin count outside `1..=MAX_TICKS`.
    pub fn new(
        canvas: Canvas,
        axes_rect: AxesRect,
        x_limits: AxisRange,
        y_limits: AxisRange,
        x: AxisConfig,
        y: AxisConfig,
    ) -> Result<Self, AxesError> {
        if !axes_rect.is_inside(canvas) {
            return Err(AxesError::AxesRectOutsideCanvas);
        }
        for (axis, limits) in [(AxisName::X, x_limits), (AxisName::Y, y_limits)] {
            if limits.span() == 0.0 {
                return Err(AxesError::DegenerateRange { axis });
            }
        }
        Ok(Self {
            canvas,
            axes_rect,
            x_limits,
            y_limits,
            x: prepare_axis(canvas.dpi(), x)?,
            y: prepare_axis(canvas.dpi(), y)?,
        })
    }

    /// Validated canvas.
    pub fn canvas(self) -> Canvas {
        self.canvas
    }

    /// Validated axes rectangle in display pixels.
    pub fn axes_rect(self) -> AxesRect {
        self.axes_rect
    }

    /// X view interval in data space, in caller order.
    pub fn x_limits(self) -> AxisRange {
        self.x_limits
    }

    /// Y view interval in data space, in caller order.
    pub fn y_limits(self) -> AxisRange {
        self.y_limits
    }

    /// X axis configuration in physical pixels.
    pub(crate) fn x_axis(self) -> PreparedAxis {
        self.x
    }

    /// Y axis configuration in physical pixels.
    pub(crate) fn y_axis(self) -> PreparedAxis {
        self.y
    }
}

fn prepare_axis(dpi: f64, config: AxisConfig) -> Result<PreparedAxis, AxesError> {
    if config.nbins == 0 || config.nbins > MAX_TICKS {
        return Err(AxesError::Axis(crate::solve::AxisError::InvalidParameter {
            name: "nbins",
        }));
    }
    let tick_length_px = points_to_pixels("tick_length", config.tick.length_pt, dpi)?;
    let tick_width_px = points_to_pixels("tick_width", config.tick.width_pt, dpi)?;
    let tick_pad_px = points_to_pixels("tick_pad", config.tick.pad_pt, dpi)?;
    let label_font_size_px = font_size_to_pixels(config.label.font_size_pt, dpi)?;
    validate_power_limits(config.label.power_limits)?;
    validate_offset_threshold(config.label.offset_threshold)?;
    Ok(PreparedAxis {
        nbins: config.nbins,
        direction: config.tick.direction,
        tick_length_px,
        tick_width_px,
        tick_pad_px,
        label_font_size_px,
        unicode_minus: config.label.unicode_minus,
        offset_mode: config.label.offset_mode,
        scientific: config.label.scientific,
        power_limits: config.label.power_limits,
        offset_threshold: config.label.offset_threshold,
    })
}

/// Reject exponents the shared formatter cannot represent or invert.
///
/// `ScalarFormatter` turns a forced exponent into `10^exponent`; values
/// outside the shared `-323..=308` power range would fail during formatting.
/// An inverted band has no meaning in the formatter's `oom <= lower ||
/// oom >= upper` test, so it is rejected at the boundary.
fn validate_power_limits((lower, upper): (i32, i32)) -> Result<(), AxesError> {
    let supported = MIN_POWER_OF_TEN..=MAX_POWER_OF_TEN;
    if supported.contains(&lower) && supported.contains(&upper) && lower <= upper {
        Ok(())
    } else {
        Err(AxesError::InvalidFormatterParameter {
            name: "power_limits",
        })
    }
}

/// Reject thresholds whose `10^(threshold - 1)` scale is not representable.
fn validate_offset_threshold(threshold: usize) -> Result<(), AxesError> {
    if threshold <= MAX_OFFSET_THRESHOLD {
        Ok(())
    } else {
        Err(AxesError::InvalidFormatterParameter {
            name: "offset_threshold",
        })
    }
}

fn points_to_pixels(name: &'static str, points: f64, dpi: f64) -> Result<f64, AxesError> {
    let pixels = points * dpi / 72.0;
    if points.is_finite() && points >= 0.0 && pixels.is_finite() && pixels >= 0.0 {
        Ok(pixels)
    } else {
        Err(AxesError::InvalidStyleParameter { name })
    }
}

fn font_size_to_pixels(points: f64, dpi: f64) -> Result<f64, AxesError> {
    let pixels = points * dpi / 72.0;
    if points.is_finite() && points > 0.0 && pixels.is_finite() && pixels > 0.0 {
        Ok(pixels)
    } else {
        Err(AxesError::InvalidStyleParameter {
            name: "label_fontsize",
        })
    }
}
