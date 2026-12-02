//! Pure multiline box composition, following pinned Matplotlib Text._get_layout.
//! Line shaping and font resources remain owned by TextService.
mod service;
pub use service::{PlainLayoutError, PlainTextLayout};

/// Width, ink height and descent supplied by a line measurement owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMeasurement {
    /// Horizontal advance in physical pixels.
    pub width: f64,
    /// Ink height in physical pixels.
    pub height: f64,
    /// Distance below the baseline in physical pixels.
    pub descent: f64,
}

/// Font-wide vertical metrics in physical pixels, before line-gap suppression.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontHeight {
    /// Distance above the baseline in physical pixels.
    pub ascent: f64,
    /// Distance below the baseline in physical pixels.
    pub descent: f64,
    /// Additional interline gap in physical pixels.
    pub gap: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
/// Horizontal box or multiline alignment.
pub enum HorizontalAlignment {
    /// Align the left edge.
    Left,
    /// Align the midpoint.
    Center,
    /// Align the right edge.
    Right,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
/// Vertical alignment, including the last-line baseline modes.
pub enum VerticalAlignment {
    /// Align the top edge.
    Top,
    /// Align the bottom edge.
    Bottom,
    /// Align the midpoint.
    Center,
    /// Align the baseline.
    Baseline,
    /// Align half the accumulated baseline extent.
    CenterBaseline,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
/// Order of alignment and rotation.
pub enum RotationMode {
    /// Rotate the box before alignment.
    Default,
    /// Align in unrotated coordinates, then rotate the anchor.
    Anchor,
    /// Select horizontal tick alignment from the angle.
    XTick,
    /// Select vertical tick alignment from the angle.
    YTick,
}
#[derive(Debug, Clone, Copy, PartialEq)]
/// Native line-height policy.
pub enum LineSpacing {
    /// Enlarge each line to the font extents and line gap.
    Normal,
    /// Fixed multiple of the font ascent plus descent.
    Multiple(f64),
}

/// All geometry-affecting options; absolute position and color are absent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineLayoutOptions {
    /// Rotation in degrees, normalized modulo 360.
    pub angle: f64,
    /// Horizontal alignment of the complete box.
    pub horizontal: HorizontalAlignment,
    /// Vertical alignment of the complete box.
    pub vertical: VerticalAlignment,
    /// Alignment of each line within the widest line.
    pub multiline: HorizontalAlignment,
    /// Order and tick-specific policy of alignment.
    pub rotation_mode: RotationMode,
    /// Font-based or explicit fixed line spacing.
    pub spacing: LineSpacing,
}

/// One line's spacing-expanded metrics and baseline-relative placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionedLine {
    /// Horizontal advance in physical pixels.
    pub width: f64,
    /// Distance above the baseline in physical pixels.
    pub ascent: f64,
    /// Distance below the baseline in physical pixels.
    pub descent: f64,
    /// Baseline origin relative to the aligned text anchor.
    pub origin: [f64; 2],
}

/// Geometry product matching Text._get_layout, without borrowed Python state.
#[derive(Debug, Clone, PartialEq)]
pub struct LineLayout {
    /// Rotated axis-aligned bounds (x, y, width, height).
    pub bounds: [f64; 4],
    /// Positioned lines in input order.
    pub lines: Vec<PositionedLine>,
    /// Rotated bottom-left corner of the unrotated text box.
    pub box_corner: [f64; 2],
    /// Width and height of the text box before rotation.
    pub unrotated_size: [f64; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Explicit failures of box composition.
pub enum LineLayoutError {
    /// No line records supplied, including no record for an empty string.
    EmptyLines,
    /// Nonfinite input or unrepresentable output geometry.
    NumericLimit,
    /// Rotation lies outside the existing quarter-turn profile.
    UnsupportedRotation,
    /// Output storage could not be reserved.
    Allocation,
}
impl std::fmt::Display for LineLayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line layout: {self:?}")
    }
}
impl std::error::Error for LineLayoutError {}

/// Compose measured lines. Empty strings are represented by one zero line.
/// Numeric line spacing follows upstream, including finite zero/negative values.
pub fn compose_lines(
    measured: &[LineMeasurement],
    font: FontHeight,
    options: LineLayoutOptions,
) -> Result<LineLayout, LineLayoutError> {
    if measured.is_empty() {
        return Err(LineLayoutError::EmptyLines);
    }
    if ![font.ascent, font.descent, font.gap, options.angle]
        .iter()
        .all(|v| v.is_finite())
        || measured
            .iter()
            .any(|m| ![m.width, m.height, m.descent].iter().all(|v| v.is_finite()))
        || matches!(options.spacing,LineSpacing::Multiple(v) if !v.is_finite())
    {
        return Err(LineLayoutError::NumericLimit);
    }
    let angle = options.angle.rem_euclid(360.);
    // Preserve upstream trigonometric rounding, including quarter turns.
    let (sin, cos) = angle.to_radians().sin_cos();
    let rotate = |[x, y]: [f64; 2]| {
        if angle == 0. {
            [x, y]
        } else {
            [cos * x - sin * y, sin * x + cos * y]
        }
    };
    let gap = if measured.len() == 1 { 0. } else { font.gap };
    let mut lines = Vec::new();
    lines
        .try_reserve_exact(measured.len())
        .map_err(|_| LineLayoutError::Allocation)?;
    let mut y = 0.;
    let mut baseline = 0.;
    let mut descent = 0.;
    let mut width = f64::NEG_INFINITY;
    for m in measured {
        let mut a = m.height - m.descent;
        let mut d = m.descent;
        match options.spacing {
            LineSpacing::Normal => {
                a = a.max(font.ascent) + gap / 2.;
                d = d.max(font.descent) + gap / 2.;
            }
            LineSpacing::Multiple(spacing) => {
                let leading = spacing * (font.ascent + font.descent) - (a + d);
                a += leading / 2.;
                d += leading / 2.;
            }
        }
        baseline = a - y;
        y -= a;
        lines.push(PositionedLine {
            width: m.width,
            ascent: a,
            descent: d,
            origin: [0., y],
        });
        y -= d;
        descent = d;
        width = width.max(m.width);
    }
    let corners = [[0., y], [0., 0.], [width, 0.], [width, y]];
    let rotated = corners.map(rotate);
    let xmin = rotated.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let xmax = rotated
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let ymin = rotated.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let ymax = rotated
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let height_rot = ymax - ymin;
    let mut ha = options.horizontal;
    let mut va = options.vertical;
    if options.rotation_mode == RotationMode::XTick {
        ha = horizontal_for_tick_angle(angle, options.vertical);
    }
    if options.rotation_mode == RotationMode::YTick {
        va = vertical_for_tick_angle(angle, options.horizontal);
    }
    let offset = if options.rotation_mode == RotationMode::Anchor {
        rotate([
            horizontal(ha, 0., width),
            vertical(va, y, 0., -baseline, -baseline / 2.),
        ])
    } else {
        [
            horizontal(ha, xmin, xmax),
            vertical(
                va,
                ymin,
                ymax,
                ymin + descent,
                ymin + height_rot - baseline / 2.,
            ),
        ]
    };
    for line in &mut lines {
        line.origin[0] = match options.multiline {
            HorizontalAlignment::Left => 0.,
            HorizontalAlignment::Center => width / 2. - line.width / 2.,
            HorizontalAlignment::Right => width - line.width,
        };
        let point = rotate(line.origin);
        line.origin = [point[0] - offset[0], point[1] - offset[1]];
    }
    let bounds = [xmin - offset[0], ymin - offset[1], xmax - xmin, height_rot];
    let corner = [rotated[0][0] - offset[0], rotated[0][1] - offset[1]];
    if !bounds.iter().chain(corner.iter()).all(|v| v.is_finite()) {
        return Err(LineLayoutError::NumericLimit);
    }
    Ok(LineLayout {
        bounds,
        lines,
        box_corner: corner,
        unrotated_size: [width, -y],
    })
}

fn horizontal_for_tick_angle(angle: f64, vertical: VerticalAlignment) -> HorizontalAlignment {
    use HorizontalAlignment::{Center, Left, Right};
    let bottom = vertical == VerticalAlignment::Bottom;
    if angle <= 10.
        || (85. ..=95.).contains(&angle)
        || angle >= 350.
        || (170. ..=190.).contains(&angle)
        || (265. ..=275.).contains(&angle)
    {
        Center
    } else if (angle > 10. && angle < 85.) || (angle > 190. && angle < 265.) {
        if bottom { Left } else { Right }
    } else if bottom {
        Right
    } else {
        Left
    }
}
fn vertical_for_tick_angle(angle: f64, horizontal: HorizontalAlignment) -> VerticalAlignment {
    use VerticalAlignment::{Baseline, Center, Top};
    let left = horizontal == HorizontalAlignment::Left;
    if angle <= 10.
        || angle >= 350.
        || (170. ..=190.).contains(&angle)
        || (80. ..=100.).contains(&angle)
        || (260. ..=280.).contains(&angle)
    {
        Center
    } else if (angle > 190. && angle < 260.) || (angle > 10. && angle < 80.) {
        if left { Baseline } else { Top }
    } else if left {
        Top
    } else {
        Baseline
    }
}

fn horizontal(alignment: HorizontalAlignment, min: f64, max: f64) -> f64 {
    match alignment {
        HorizontalAlignment::Left => min,
        HorizontalAlignment::Center => (min + max) / 2.,
        HorizontalAlignment::Right => max,
    }
}
fn vertical(
    alignment: VerticalAlignment,
    min: f64,
    max: f64,
    baseline: f64,
    center_baseline: f64,
) -> f64 {
    match alignment {
        VerticalAlignment::Top => max,
        VerticalAlignment::Bottom => min,
        VerticalAlignment::Center => (min + max) / 2.,
        VerticalAlignment::Baseline => baseline,
        VerticalAlignment::CenterBaseline => center_baseline,
    }
}

#[cfg(test)]
mod tests;
