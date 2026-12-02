use super::{Box2, union};
use crate::solve::axes::layout::Side;

/// Measured inputs of the standard label and offset-text placement methods.
#[derive(Debug, Clone, Copy)]
pub struct AxisFurnitureRequest<'a> {
    /// Label side, also identifying the horizontal or vertical axis.
    pub label_side: Side,
    /// Whether automatic axis-label positioning is enabled.
    pub automatic_label: bool,
    /// Current label position in the Artist's blended coordinates.
    pub label_position: [f64; 2],
    /// Current offset-text position in its blended coordinates.
    pub offset_position: [f64; 2],
    /// Display-space axes bounds used when no local tick labels exist.
    pub axes: Box2,
    /// Measured corresponding spine, or axes bounds when the spine is absent.
    pub label_spine: Box2,
    /// Optional colorbar outline extent for a vertical axis.
    pub outline: Option<Box2>,
    /// Label1 boxes from this axis and explicitly aligned sibling axes.
    pub aligned_primary: &'a [Box2],
    /// Label2 boxes from this axis and explicitly aligned sibling axes.
    pub aligned_secondary: &'a [Box2],
    /// This axis's own visible in-layout label1 boxes.
    pub primary: &'a [Box2],
    /// This axis's own visible in-layout label2 boxes.
    pub secondary: &'a [Box2],
    /// Horizontal offset text follows the top tick position when true.
    pub offset_at_top: bool,
    /// Label-to-spine/tick-label spacing in points, including negative values.
    pub label_pad_pt: f64,
    /// Standard offset-text spacing in points.
    pub offset_pad_pt: f64,
    /// Figure resolution; point conversion preserves upstream operation order.
    pub dpi: f64,
}

/// Standard label and offset-text positions, ready for the same query/draw owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisFurniture {
    /// Resulting axis-label Artist position.
    pub label_position: [f64; 2],
    /// Resulting offset-text Artist position.
    pub offset_position: [f64; 2],
}

/// Compose standard X/Y label and offset anchors without calling a measurer.
pub fn axis_furniture(request: AxisFurnitureRequest<'_>) -> AxisFurniture {
    let mut label = request.label_position;
    let mut offset = request.offset_position;
    let primary = matches!(request.label_side, Side::Bottom | Side::Left);
    if request.automatic_label {
        let boxes = if primary {
            request.aligned_primary
        } else {
            request.aligned_secondary
        };
        let bounds = union(std::iter::once(request.label_spine).chain(boxes.iter().copied()))
            .unwrap_or(request.label_spine);
        let pad = request.label_pad_pt * request.dpi / 72.;
        match request.label_side {
            Side::Bottom => label[1] = bounds.min_y - pad,
            Side::Top => label[1] = bounds.max_y + pad,
            Side::Left => label[0] = bounds.min_x - pad,
            Side::Right => label[0] = bounds.max_x + pad,
        }
    }
    let pad = request.offset_pad_pt * request.dpi / 72.;
    if matches!(request.label_side, Side::Bottom | Side::Top) {
        offset[1] = if request.offset_at_top {
            union(request.secondary.iter().copied()).map_or(request.axes.max_y, |b| b.max_y) + pad
        } else {
            union(request.primary.iter().copied()).map_or(request.axes.min_y, |b| b.min_y) - pad
        };
    } else {
        offset[1] = request.outline.unwrap_or(request.axes).max_y + pad;
    }
    AxisFurniture {
        label_position: label,
        offset_position: offset,
    }
}
