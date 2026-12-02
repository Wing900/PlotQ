use super::{Box2, union};
use crate::solve::axes::{TickDirection, layout::Side};

/// One representative drawn tick from a major/minor tick group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpineTick {
    /// Tick length in points.
    pub size_pt: f64,
    /// Inward, outward or straddling direction.
    pub direction: TickDirection,
    /// Visibility of the first-side tick line.
    pub primary_visible: bool,
    /// Visibility of the second-side tick line.
    pub secondary_visible: bool,
}

/// Standard Spine.get_window_extent padding over the already transformed path.
/// The representative tick selection belongs to the declared Axis product.
pub fn spine_extent(
    base: Box2,
    side: Side,
    dpi: f64,
    axis_visible: bool,
    ticks: &[SpineTick],
) -> Box2 {
    if !axis_visible {
        return base;
    }
    let padded = ticks.iter().map(|tick| {
        let outward = tick.direction.outward_fraction();
        let pad_out = outward * tick.size_pt / 72. * dpi;
        let pad_in = (1. - outward) * tick.size_pt / 72. * dpi;
        let mut bounds = base;
        if tick.primary_visible {
            match side {
                Side::Left => {
                    bounds.min_x -= pad_out;
                    bounds.max_x += pad_in;
                }
                Side::Bottom => {
                    bounds.min_y -= pad_out;
                    bounds.max_y += pad_in;
                }
                _ => {}
            }
        }
        if tick.secondary_visible {
            match side {
                Side::Right => {
                    bounds.max_x += pad_out;
                    bounds.min_x -= pad_in;
                }
                // Upstream deliberately uses pad_out on both top-spine edges.
                Side::Top => {
                    bounds.max_y += pad_out;
                    bounds.min_y -= pad_out;
                }
                _ => {}
            }
        }
        bounds
    });
    union(std::iter::once(base).chain(padded)).unwrap_or(base)
}
