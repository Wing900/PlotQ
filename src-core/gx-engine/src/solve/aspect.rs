//! Device-independent Axes box and scaled-data aspect adjustment.

use super::{AxisError, AxisRange};

/// A figure-relative, bottom-left-origin rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxesBox {
    /// Left edge in figure coordinates.
    pub left: f64,
    /// Bottom edge in figure coordinates.
    pub bottom: f64,
    /// Width in figure coordinates.
    pub width: f64,
    /// Height in figure coordinates.
    pub height: f64,
}

/// Which input may change to satisfy an aspect constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adjustable {
    /// Shrink the Axes rectangle, preserving ranges.
    Box,
    /// Preserve the rectangle and expand or shrink a data view.
    DataLimits,
}

/// Immutable aspect declaration, with ranges already in scale coordinates.
#[derive(Debug, Clone, Copy)]
pub struct AspectRequest {
    /// Original rectangle before prior frame aspect adjustment.
    pub position: AxesBox,
    /// Physical figure/subfigure height divided by width.
    pub figure_aspect: f64,
    /// Desired y/x unit-size ratio; None denotes automatic aspect.
    pub data_aspect: Option<f64>,
    /// Optional fixed physical height/width box ratio.
    pub box_aspect: Option<f64>,
    /// Horizontal/vertical anchor fractions; e.g. center is [0.5, 0.5].
    pub anchor: [f64; 2],
    /// Whether box or ranges may change.
    pub adjustable: Adjustable,
    /// Scaled view ranges, retaining axis direction.
    pub view: [AxisRange; 2],
    /// Scaled data limits, None for an empty source.
    pub data: [Option<AxisRange>; 2],
    /// Membership in shared x/y groups.
    pub shared: [bool; 2],
    /// Membership in a twinned-Axes group.
    pub twinned: bool,
    /// Whether x/y limits may autoscale (used for fixed-limit diagnostics).
    pub autoscale: [bool; 2],
}

/// Aspect result; callers inverse-transform changed limits before publication.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AspectSolution {
    /// Active Axes rectangle.
    pub position: AxesBox,
    /// Scaled ranges preserving each original axis direction.
    pub view: [AxisRange; 2],
    /// Axis index of an overridden fixed limit, if any.
    pub fixed_limit_overridden: Option<usize>,
}

/// Solve box/anchor and datalim aspect with Matplotlib's shared-axis rules.
pub fn solve_aspect(request: AspectRequest) -> Result<AspectSolution, AxisError> {
    solve_aspect_with_data_spans(
        request,
        request
            .data
            .map(|v| v.map_or(f64::NEG_INFINITY, |v| v.max() - v.min())),
    )
}

/// Solve with directed transformed data spans, including IEEE empty/masked spans.
/// Data extents can decrease under user transforms; their sign is meaningful.
pub fn solve_aspect_with_data_spans(
    request: AspectRequest,
    spans: [f64; 2],
) -> Result<AspectSolution, AxisError> {
    let mut result = prepare_aspect(request)?;
    let Some(ratio) = adjustment_ratio(request, result.position) else {
        return Ok(result);
    };
    let xsize = request.view[0].span().max(1e-30);
    let ysize = request.view[1].span().max(1e-30);
    let y_expander = ratio * xsize / ysize - 1.0;

    if request.shared == [true, true] {
        return Err(AxisError::InvalidParameter {
            name: "datalim aspect with both axes shared",
        });
    }
    let xr = 1.05 * spans[0];
    let yr = 1.05 * spans[1];
    let target_y = ratio * xsize;
    let target_x = ysize / ratio;
    let adjust_y = !request.shared[1]
        && (request.shared[0]
            || if xsize - xr > 0.0 && ysize - yr > 0.0 {
                (target_y - yr > 0.0 && y_expander < 0.0)
                    || (target_x - xr < 0.0 && y_expander > 0.0)
            } else {
                y_expander > 0.0
            });
    let index = if adjust_y { 1 } else { 0 };
    let target = if adjust_y { target_y } else { target_x };
    let view = request.view[index];
    let center = 0.5 * (view.min() + view.max());
    let low = center - target / 2.0;
    let high = center + target / 2.0;
    result.view[index] = if view.is_reversed() {
        AxisRange::new(high, low)?
    } else {
        AxisRange::new(low, high)?
    };
    result.fixed_limit_overridden = (!request.autoscale[index]).then_some(index);
    Ok(result)
}

/// Resolve the active box before querying transformed data extents.
pub fn prepare_aspect(request: AspectRequest) -> Result<AspectSolution, AxisError> {
    validate(request)?;
    let mut result = AspectSolution {
        position: request.position,
        view: request.view,
        fixed_limit_overridden: None,
    };
    if request.data_aspect.is_none() && request.box_aspect.is_none() {
        return Ok(result);
    }
    let xsize = request.view[0].span().max(1e-30);
    let ysize = request.view[1].span().max(1e-30);
    if request.adjustable == Adjustable::Box {
        if request.twinned {
            return Err(AxisError::InvalidParameter {
                name: "twinned adjustable box",
            });
        }
        if let Some(aspect) = request.data_aspect {
            result.position = shrink(
                request.position,
                aspect * ysize / xsize,
                request.figure_aspect,
                request.anchor,
            )?;
        }
        return Ok(result);
    }
    if let Some(box_aspect) = request.box_aspect {
        result.position = shrink(
            request.position,
            box_aspect,
            request.figure_aspect,
            request.anchor,
        )?;
    }
    Ok(result)
}

/// Determine whether data extents must be read after position publication.
/// This staging preserves user transform callback order without a layout cache.
pub fn requires_data(request: AspectRequest) -> Result<bool, AxisError> {
    let prepared = prepare_aspect(request)?;
    Ok(adjustment_ratio(request, prepared.position).is_some())
}

fn adjustment_ratio(request: AspectRequest, position: AxesBox) -> Option<f64> {
    if request.adjustable == Adjustable::Box {
        return None;
    }
    let aspect = request.data_aspect?;
    let ratio = request.figure_aspect * position.height / position.width / aspect;
    let expander =
        ratio * request.view[0].span().max(1e-30) / request.view[1].span().max(1e-30) - 1.;
    (expander.abs() >= 0.005).then_some(ratio)
}

fn shrink(
    position: AxesBox,
    aspect: f64,
    figure_aspect: f64,
    anchor: [f64; 2],
) -> Result<AxesBox, AxisError> {
    let mut width = position.width;
    let mut height = width * aspect / figure_aspect;
    if height > position.height {
        height = position.height;
        width = height * figure_aspect / aspect;
    }
    let result = AxesBox {
        left: position.left + anchor[0] * (position.width - width),
        bottom: position.bottom + anchor[1] * (position.height - height),
        width,
        height,
    };
    if [result.left, result.bottom, result.width, result.height]
        .iter()
        .all(|v| v.is_finite())
        && width >= 0.0
        && height >= 0.0
    {
        Ok(result)
    } else {
        Err(AxisError::NumericLimit {
            operation: "aspect box",
        })
    }
}

fn validate(request: AspectRequest) -> Result<(), AxisError> {
    let p = request.position;
    if ![
        p.left,
        p.bottom,
        p.width,
        p.height,
        request.figure_aspect,
        request.anchor[0],
        request.anchor[1],
    ]
    .iter()
    .all(|v| v.is_finite())
        || p.width < 0.0
        || p.height < 0.0
        // Box adjustment remains defined for empty viewports: shrink to an
        // anchored point. Datalim adjustment divides by these extents.
        || (request.adjustable == Adjustable::DataLimits
            && (p.width == 0.0 || p.height == 0.0))
        || request.figure_aspect <= 0.0
        || [request.data_aspect, request.box_aspect]
            .into_iter()
            .flatten()
            .any(|v| !v.is_finite() || v <= 0.0)
    {
        return Err(AxisError::InvalidParameter {
            name: "aspect request",
        });
    }
    Ok(())
}
