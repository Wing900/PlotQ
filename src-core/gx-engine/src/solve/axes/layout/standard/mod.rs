//! Standard Matplotlib axis furniture over explicit measured products.
//! This extends the existing layout owner; it introduces no cache or font owner.
mod furniture;
mod revision;
mod spine;
mod title;
use super::Box2;
pub use furniture::{AxisFurniture, AxisFurnitureRequest, axis_furniture};
pub use revision::StandardLayoutKey;
pub use spine::{SpineTick, spine_extent};
pub use title::{
    TitleRequest, TitleSeed, align_title_positions, title_collision_top, title_positions,
    title_raise_position,
};

fn union(boxes: impl IntoIterator<Item = Box2>) -> Option<Box2> {
    boxes
        .into_iter()
        .map(|b| {
            Box2::new(
                b.min_x.min(b.max_x),
                b.min_y.min(b.max_y),
                b.min_x.max(b.max_x),
                b.min_y.max(b.max_y),
            )
        })
        .reduce(|a, b| {
            Box2::new(
                a.min_x.min(b.min_x),
                a.min_y.min(b.min_y),
                a.max_x.max(b.max_x),
                a.max_y.max(b.max_y),
            )
        })
}

#[cfg(test)]
mod tests;
