//! Batched native Quiver geometry with explicit input and view ownership.
//!
//! Resolved automatic width/scale are returned to the Figure input owner; reuse
//! those values on later frames exactly as Quiver's first-draw initialization.
//! No Python path, renderer, cache or graphics device is consulted.

mod arrows;
mod solve;

pub use solve::solve_quiver;

use crate::model::{PathCommand, Point2};
use crate::solve::{AxisRange, scale::Scale};

/// Units used for arrow width or vector length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {
    /// Data x units.
    X,
    /// Data y units.
    Y,
    /// Data diagonal for width; transformed vector pixels for length.
    Xy,
    /// Axes width.
    Width,
    /// Axes height.
    Height,
    /// Physical display pixels.
    Dots,
    /// Inches converted by target DPI.
    Inches,
}

/// Position of the arrow relative to its offset anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pivot {
    /// Tail at the anchor.
    Tail,
    /// Midpoint at the anchor.
    Middle,
    /// Tip at the anchor.
    Tip,
}

/// Direction convention; explicit angles may broadcast from a single value.
#[derive(Debug, Clone, Copy)]
pub enum Angles<'a> {
    /// U/V directions in display space.
    Uv,
    /// Directions after the native data transform.
    Xy,
    /// Counterclockwise degrees, with nonfinite/masked values treated as zero.
    Degrees(Component<'a>),
}

/// Scalar component with an optional mask, independently broadcastable.
#[derive(Debug, Clone, Copy)]
pub struct Component<'a> {
    /// Raw numeric samples, of length N or one.
    pub values: &'a [f64],
    /// Optional source mask, length N or one. True denotes masked.
    pub mask: Option<&'a [bool]>,
}

/// Native nonlinear data-coordinate projection.
#[derive(Debug, Clone, Copy)]
pub struct DataTransform {
    /// Built-in axis scales.
    pub scales: [Scale; 2],
    /// Data view limits, retaining axis direction.
    pub limits: [AxisRange; 2],
    /// Display limits, including viewport origin.
    pub display: [AxisRange; 2],
    /// Clip nonpositive log coordinates to -1000 in scale space; false masks.
    pub log_clip: [bool; 2],
}

/// View-dependent inputs; no raw data scan is needed to assemble these fields.
#[derive(Debug, Clone, Copy)]
pub struct QuiverView {
    /// Native axes data transform, independent of the offset transform.
    pub data_transform: DataTransform,
    /// Affine offset transform [a,b,c,d,e,f]: (ax+cy+e, bx+dy+f).
    pub offset_transform: [f64; 6],
    /// Physical Axes width and height.
    pub axes_size: Point2,
    /// Signed original data-view width and height, before log transformation.
    pub view_span: Point2,
    /// Maximum absolute data-limit endpoint, from retained native bounds.
    pub data_extent_max: f64,
    /// Root Figure DPI.
    pub dpi: f64,
}

/// Arrow shape and scaling inputs, separate from colors and stroke style.
#[derive(Debug, Clone, Copy)]
pub struct QuiverStyle {
    /// Length divisor, None computes an automatic value once.
    pub scale: Option<f64>,
    /// Shaft width, None computes an automatic value once.
    pub width: Option<f64>,
    /// Width unit convention.
    pub units: Units,
    /// Length unit convention, None uses width units.
    pub scale_units: Option<Units>,
    /// Arrow anchor convention.
    pub pivot: Pivot,
    /// Head width in shaft-width units.
    pub headwidth: f64,
    /// Head length in shaft-width units.
    pub headlength: f64,
    /// Head axis length in shaft-width units.
    pub headaxislength: f64,
    /// Minimum shaft/head ratio.
    pub minshaft: f64,
    /// Length below which a hexagonal dot replaces the arrow.
    pub minlength: f64,
}

impl Default for QuiverStyle {
    fn default() -> Self {
        Self {
            scale: None,
            width: None,
            units: Units::Width,
            scale_units: None,
            pivot: Pivot::Tail,
            headwidth: 3.0,
            headlength: 5.0,
            headaxislength: 4.5,
            minshaft: 1.0,
            minlength: 1.0,
        }
    }
}

/// One batched vector-field declaration.
#[derive(Debug, Clone, Copy)]
pub struct QuiverRequest<'a> {
    /// Original X/Y positions used for direction calculation.
    pub xy: &'a [Point2],
    /// Current offsets; set_offsets may change these independently of X/Y.
    pub offsets: &'a [Point2],
    /// Raw U component and mask.
    pub u: Component<'a>,
    /// Raw V component and mask.
    pub v: Component<'a>,
    /// Optional raw scalar colors. Their mask/nonfinite values mask arrows;
    /// actual normalization and LUT lookup belong to the shared color solver.
    pub color: Option<Component<'a>>,
    /// Direction mode.
    pub angles: Angles<'a>,
    /// Geometry style.
    pub style: QuiverStyle,
    /// View/target declaration.
    pub view: QuiverView,
}

/// One arrow in contiguous batch storage, preserving the original source slot.
#[derive(Debug, Clone, PartialEq)]
pub struct QuiverArrow {
    /// Eight official local vertices before the pixel/offset transform.
    pub vertices: [Point2; 8],
    /// Transformed display-space anchor.
    pub offset: Point2,
    /// False for masked or nonfinite geometry; its source slot still exists.
    pub visible: bool,
    /// True when the short-vector hexagon replaces shaft/head geometry.
    pub dot: bool,
}

/// Batched geometry and resolved first-draw values.
#[derive(Debug, Clone, PartialEq)]
pub struct QuiverGeometry {
    /// One contiguous entry per source position, including masked arrows.
    pub arrows: Vec<QuiverArrow>,
    /// Resolved scale; owners retain this until explicitly reset.
    pub scale: f64,
    /// Resolved width; owners retain this until explicitly reset.
    pub width: f64,
    /// Arrow-width units to display pixels (may be negative for reversed units).
    pub pixels_per_unit: f64,
}

impl QuiverGeometry {
    /// Append one arrow directly to native typed path storage. Dot outlines
    /// contain six corners and one ClosePath, avoiding redundant traversal.
    pub fn append_path(
        &self,
        index: usize,
        commands: &mut Vec<PathCommand>,
    ) -> Result<(), QuiverError> {
        let arrow = self
            .arrows
            .get(index)
            .ok_or(QuiverError::Invalid("arrow index"))?;
        if !arrow.visible {
            return Ok(());
        }
        let count = if arrow.dot { 6 } else { 8 };
        commands
            .try_reserve(count + usize::from(arrow.dot))
            .map_err(|_| QuiverError::Allocation)?;
        for (index, point) in arrow.vertices[..count].iter().enumerate() {
            let display = [
                point[0] * self.pixels_per_unit + arrow.offset[0],
                point[1] * self.pixels_per_unit + arrow.offset[1],
            ];
            commands.push(if index == 0 {
                PathCommand::MoveTo(display)
            } else {
                PathCommand::LineTo(display)
            });
        }
        if arrow.dot {
            commands.push(PathCommand::ClosePath);
        }
        Ok(())
    }
}

/// Recoverable input/shape/allocation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuiverError {
    /// Invalid declaration or input length.
    Invalid(&'static str),
    /// Native batch allocation failed.
    Allocation,
}

impl std::fmt::Display for QuiverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "quiver: {self:?}")
    }
}
impl std::error::Error for QuiverError {}

#[cfg(test)]
mod tests;
