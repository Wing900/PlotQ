//! Orchestration of one linear Axes assembly.
//!
//! The solver builds the shared locator and formatter once per axis, keeps
//! every located tick, applies the official visible-interval rule, and hands
//! drawn ticks to the pure placement functions. It owns no state and produces
//! no device resources.
use super::placement;
use super::request::PreparedAxis;
use super::{
    AxesError, AxesRect, AxesRequest, AxesSolution, AxisName, AxisSolution, OffsetText,
    ResolvedLabelStyle, ResolvedTickStyle, TickSolution,
};
use crate::solve::{AxisRange, LinearTransform, MaxNLocator, ScalarFormatter};

/// Relative tolerance of Matplotlib's `_interval_contains_close`.
const DRAW_TOLERANCE: f64 = 1e-10;

/// Solve spines, major tick marks, tick labels and anchors for one linear
/// Axes.
///
/// The request has already validated `nbins`, limits and style lengths, so
/// this call performs one locator pass, one formatter pass and O(tick)
/// mapping and assembly per axis. Ticks outside the view interval stay in the
/// result and are marked undrawn; they are never clamped or removed.
///
/// The output is plain display data: no glyph raster, text layout, GPU work or
/// second renderer is involved. This is a per-view solve, not part of the
/// per-point curve hot path.
///
/// # Errors
///
/// Propagates locator/formatter failures as [`AxesError::Axis`] and mapping
/// failures as [`AxesError::Transform`].
pub fn solve_axes(request: &AxesRequest) -> Result<AxesSolution, AxesError> {
    let request = *request;
    let rect = request.axes_rect();
    let x_limits = request.x_limits();
    let y_limits = request.y_limits();
    let transform = LinearTransform::new(
        [x_limits.min(), x_limits.max()],
        [y_limits.min(), y_limits.max()],
        [rect.width_px(), rect.height_px()],
    )?;
    let spines = placement::spines(rect, transform, x_limits, y_limits)?;
    let x_axis = solve_axis(AxisName::X, request.x_axis(), rect, transform, x_limits)?;
    let y_axis = solve_axis(AxisName::Y, request.y_axis(), rect, transform, y_limits)?;
    Ok(AxesSolution::new(
        rect, x_limits, y_limits, spines, x_axis, y_axis,
    ))
}

fn solve_axis(
    axis: AxisName,
    config: PreparedAxis,
    rect: AxesRect,
    transform: LinearTransform,
    limits: AxisRange,
) -> Result<AxisSolution, AxesError> {
    let locator = MaxNLocator::new(config.nbins)?;
    let locations = locator.tick_values(limits)?;

    let mut formatter = ScalarFormatter::new();
    formatter.set_use_offset(config.offset_mode)?;
    formatter.set_scientific(config.scientific);
    formatter.set_power_limits(config.power_limits);
    formatter.set_offset_threshold(config.offset_threshold);
    formatter.set_unicode_minus(config.unicode_minus);
    let formatted = formatter.format(&locations, limits)?;

    let (low, high) = limits.sorted();
    let tolerance = (high - low) * DRAW_TOLERANCE;
    let mut ticks = Vec::with_capacity(locations.len());
    for (value, label) in locations.iter().zip(formatted.labels()) {
        let drawn = *value >= low - tolerance && *value <= high + tolerance;
        let geometry = if drawn {
            Some(placement::tick_geometry(
                axis,
                rect,
                transform,
                *value,
                config.tick_length_px,
                config.tick_pad_px,
                config.direction,
            )?)
        } else {
            None
        };
        ticks.push(TickSolution::new(*value, drawn, label.clone(), geometry));
    }

    let offset = OffsetText::new(
        formatted.offset().to_owned(),
        formatted.offset_value(),
        formatted.order_of_magnitude(),
        formatted.decimals(),
    );
    let tick_style = ResolvedTickStyle::new(
        config.tick_length_px,
        config.tick_width_px,
        config.tick_pad_px,
        config.direction,
    );
    let label_style = ResolvedLabelStyle::new(config.label_font_size_px);
    Ok(AxisSolution::new(ticks, offset, tick_style, label_style))
}
