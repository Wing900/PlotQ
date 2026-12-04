//! Borrowed mesh authority and independent Figure views.
use crate::render::primitives::fill::{FillHandle, FillScene};
use crate::solve::LinearTransform;
/// One resident mesh with its own data-to-display transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FigureFill {
    /// Full owner/slot/generation identity.
    pub handle: FillHandle,
    /// Independent mapping to physical pixels.
    pub transform: LinearTransform,
}
/// Every request and handle must appear exactly once in the item order.
pub struct FigureFills<'a> {
    /// CPU geometry and style authority.
    pub scene: &'a FillScene,
    /// FigurePrimitive::Fill indexes this slice.
    pub requests: &'a [FigureFill],
}
