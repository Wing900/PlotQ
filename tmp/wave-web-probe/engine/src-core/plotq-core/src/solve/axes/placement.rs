//! Pure display placement for the four spines, major tick marks and tick
//! label anchors.
//!
//! Every function is stateless and allocates nothing. Inputs are already
//! converted to physical pixels by [`super::AxesRequest`], so this module
//! applies no DPI or point conversion. The data-to-display mapping is the
//! shared f64 [`LinearTransform`], used once per located tick.
//!
//! The behavior follows Matplotlib 3.11.2:
//!
//! - Spines sit on the axes rectangle edge (`Spine.linear_spine`,
//!   `get_spine_transform` with `('outward', 0)`), and their endpoints are the
//!   two view endpoints in caller order (`Spine._adjust_location`).
//! - Tick marks are the tick-line markers scaled by the tick length in pixels
//!   (`lines.py:903-910`, `Tick._apply_tickdir`), so `out` spans the full
//!   length outward, `in` the full length inward and `inout` half either way.
//! - The label anchor is the spine point offset by
//!   `pad + tick length * outward fraction` (`Tick._pad`,
//!   `get_tick_padding`, `Axes.get_xaxis_text1_transform` /
//!   `get_yaxis_text1_transform`).
//!
//! Bottom and left are the only drawn axes in this slice; the right-side y
//! placement mirrors the left one about the plot rectangle.
use super::{
    AxesRect, AxisName, DisplayPoint, DisplaySegment, HorizontalAlign, SpineGeometry, SpineSide,
    Spines, TickDirection, TickGeometry, VerticalAlign, YLabelSide,
};
use crate::solve::{AxisRange, LinearTransform, TransformError};

/// Build the four spine segments from the axes rectangle and view endpoints.
pub(crate) fn spines(
    rect: AxesRect,
    transform: LinearTransform,
    x_limits: AxisRange,
    y_limits: AxisRange,
) -> Result<Spines, TransformError> {
    let (x_start, x_end) = (
        rect.left_px() + map_x(transform, x_limits.min())?,
        rect.left_px() + map_x(transform, x_limits.max())?,
    );
    let (y_start, y_end) = (
        rect.bottom_px() + map_y(transform, y_limits.min())?,
        rect.bottom_px() + map_y(transform, y_limits.max())?,
    );

    let bottom = SpineGeometry::new(
        SpineSide::Bottom,
        DisplaySegment::new(
            DisplayPoint::new(x_start, rect.bottom_px()),
            DisplayPoint::new(x_end, rect.bottom_px()),
        ),
    );
    let top = SpineGeometry::new(
        SpineSide::Top,
        DisplaySegment::new(
            DisplayPoint::new(x_start, rect.top_px()),
            DisplayPoint::new(x_end, rect.top_px()),
        ),
    );
    let left = SpineGeometry::new(
        SpineSide::Left,
        DisplaySegment::new(
            DisplayPoint::new(rect.left_px(), y_start),
            DisplayPoint::new(rect.left_px(), y_end),
        ),
    );
    let right = SpineGeometry::new(
        SpineSide::Right,
        DisplaySegment::new(
            DisplayPoint::new(rect.right_px(), y_start),
            DisplayPoint::new(rect.right_px(), y_end),
        ),
    );
    Ok(Spines::new(bottom, top, left, right))
}

/// Build the tick mark segment and label anchor for one drawn tick.
///
/// `y_side` selects which vertical spine a y tick hangs from; it changes the
/// label anchor and alignment only, never the tick value or its mapping.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_geometry_side(
    axis: AxisName,
    y_side: YLabelSide,
    rect: AxesRect,
    transform: LinearTransform,
    value: f64,
    length_px: f64,
    pad_px: f64,
    direction: TickDirection,
) -> Result<TickGeometry, TransformError> {
    let half = length_px / 2.0;
    let anchor_pad = pad_px + length_px * direction.outward_fraction();
    let (segment, label_anchor, horizontal_align, vertical_align) = match axis {
        AxisName::X => {
            let x_px = rect.left_px() + map_x(transform, value)?;
            let base = rect.bottom_px();
            let segment = match direction {
                TickDirection::Out => DisplaySegment::new(
                    DisplayPoint::new(x_px, base),
                    DisplayPoint::new(x_px, base - length_px),
                ),
                TickDirection::In => DisplaySegment::new(
                    DisplayPoint::new(x_px, base),
                    DisplayPoint::new(x_px, base + length_px),
                ),
                TickDirection::InOut => DisplaySegment::new(
                    DisplayPoint::new(x_px, base - half),
                    DisplayPoint::new(x_px, base + half),
                ),
            };
            (
                segment,
                DisplayPoint::new(x_px, base - anchor_pad),
                HorizontalAlign::Center,
                VerticalAlign::Top,
            )
        }
        AxisName::Y => {
            let y_px = rect.bottom_px() + map_y(transform, value)?;
            let (base, outward, horizontal_align) = match y_side {
                YLabelSide::Left => (rect.left_px(), -1.0, HorizontalAlign::Right),
                YLabelSide::Right => (rect.right_px(), 1.0, HorizontalAlign::Left),
            };
            let segment = match direction {
                TickDirection::Out => DisplaySegment::new(
                    DisplayPoint::new(base, y_px),
                    DisplayPoint::new(base + length_px * outward, y_px),
                ),
                TickDirection::In => DisplaySegment::new(
                    DisplayPoint::new(base, y_px),
                    DisplayPoint::new(base - length_px * outward, y_px),
                ),
                TickDirection::InOut => DisplaySegment::new(
                    DisplayPoint::new(base + half * outward, y_px),
                    DisplayPoint::new(base - half * outward, y_px),
                ),
            };
            (
                segment,
                DisplayPoint::new(base + anchor_pad * outward, y_px),
                horizontal_align,
                VerticalAlign::CenterBaseline,
            )
        }
    };
    Ok(TickGeometry::new(
        segment,
        label_anchor,
        horizontal_align,
        vertical_align,
    ))
}

/// Backwards-compatible left-spine wrapper used by `solve_axes`.
pub(crate) fn tick_geometry(
    axis: AxisName,
    rect: AxesRect,
    transform: LinearTransform,
    value: f64,
    length_px: f64,
    pad_px: f64,
    direction: TickDirection,
) -> Result<TickGeometry, TransformError> {
    tick_geometry_side(
        axis,
        YLabelSide::Left,
        rect,
        transform,
        value,
        length_px,
        pad_px,
        direction,
    )
}

fn map_x(transform: LinearTransform, value: f64) -> Result<f64, TransformError> {
    Ok(transform.map([value, 0.0])?[0])
}

fn map_y(transform: LinearTransform, value: f64) -> Result<f64, TransformError> {
    Ok(transform.map([0.0, value])?[1])
}
