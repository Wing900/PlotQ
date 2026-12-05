//! Borrowed image authority with independent per-image display transforms.
use crate::render::primitives::image::{ImageDraw, ImageHandle, ImageScene};
use crate::solve::LinearTransform;

/// One image with an independent data-to-display mapping.
#[derive(Debug, Clone, Copy)]
pub struct FigureImage {
    /// Full scene owner, slot and generation identity.
    pub handle: ImageHandle,
    /// Data extent, scalar alpha and display-space clip.
    pub draw: ImageDraw,
    /// Transform evaluated independently from every other Figure primitive.
    pub transform: LinearTransform,
}
/// Immutable scene authority; each request and handle must occur exactly once.
pub struct FigureImages<'a> {
    /// Rust-owned payloads and revisions.
    pub scene: &'a ImageScene,
    /// FigurePrimitive::Image indexes this slice.
    pub requests: &'a [FigureImage],
}
