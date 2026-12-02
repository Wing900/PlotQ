use super::Box2;

/// One title's measured product at the standard reset ordinate y=1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TitleSeed {
    /// Existing Artist position, retained when automatic positioning is off.
    pub position: [f64; 2],
    /// Whether the title contains text; visibility is represented by its boxes.
    pub has_text: bool,
    /// Window extent at y=1, including the title's native text alignment.
    pub window_at_one: Box2,
    /// Tight clipped extent at y=1, or None for an entirely clipped title.
    pub tight_at_one: Option<Box2>,
    /// Affine display displacement for one unit of the title's y coordinate.
    pub display_y_column: [f64; 2],
}

/// Inputs of standard three-title orchestration.
#[derive(Debug, Clone, Copy)]
pub struct TitleRequest<'a> {
    /// False preserves all manually assigned title positions.
    pub automatic: bool,
    /// Center, left and right title products, in upstream order.
    pub titles: [TitleSeed; 3],
    /// Tops of the relevant twins, child axes and title-aligned siblings.
    pub obstacle_tops: &'a [f64],
    /// Visible nonempty y-offset tight boxes, in the declared sibling order.
    pub offset_boxes: &'a [Box2],
    /// Axes inverse transform y = scale * display_y + translation.
    pub inverse_axes_y: [f64; 2],
}

/// Place the three titles and align their final baselines.
/// Text measurement, clipping and sibling topology belong to their existing owners.
pub fn title_positions(request: TitleRequest<'_>) -> [[f64; 2]; 3] {
    let mut positions = request.titles.map(|title| title.position);
    if !request.automatic || !request.titles.iter().any(|title| title.has_text) {
        return positions;
    }
    let mut top = request
        .obstacle_tops
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    for (index, title) in request.titles.iter().enumerate() {
        positions[index][1] = 1.;
        if title.has_text
            && let Some(tight) = title.tight_at_one
        {
            for offset in request.offset_boxes {
                top = title_collision_top(top, Some(tight), *offset);
            }
        }
        if top < 0. {
            return positions;
        }
        if let Some(mut y) = title_raise_position(
            top,
            title.window_at_one.min_y,
            request.inverse_axes_y,
            false,
        ) {
            let bottom = title.window_at_one.min_y + title.display_y_column[1] * (y - 1.);
            if let Some(corrected) = title_raise_position(top, bottom, request.inverse_axes_y, true)
            {
                y = corrected;
            }
            positions[index][1] = y;
        }
    }
    align_title_positions(positions)
}

/// Update the title obstacle top for one actually visible offset-text box.
pub fn title_collision_top(top: f64, title: Option<Box2>, offset: Box2) -> f64 {
    if title.is_some_and(|title| intersects(title, offset)) {
        offset.max_y
    } else {
        top
    }
}

/// One native raise attempt. A caller may remeasure an arbitrary custom
/// transform between the first and correction attempts without a Python solver.
pub fn title_raise_position(
    top: f64,
    bottom: f64,
    inverse_axes_y: [f64; 2],
    correction: bool,
) -> Option<f64> {
    if bottom >= top {
        return None;
    }
    let display_y = if correction { 2. * top - bottom } else { top };
    Some(inverse_axes_y[0] * display_y + inverse_axes_y[1])
}

/// Align three resulting title ordinates while retaining their x coordinates.
pub fn align_title_positions(mut positions: [[f64; 2]; 3]) -> [[f64; 2]; 3] {
    let highest = positions
        .iter()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    for position in &mut positions {
        position[1] = highest;
    }
    positions
}

fn intersects(a: Box2, b: Box2) -> bool {
    a.min_x.max(b.min_x) <= a.max_x.min(b.max_x) && a.min_y.max(b.min_y) <= a.max_y.min(b.max_y)
}
