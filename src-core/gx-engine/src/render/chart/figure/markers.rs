//! Independent collection views for the additive mixed-Figure marker entry.
use crate::render::primitives::marker::{MarkerHandle, MarkerScene};
use crate::solve::LinearTransform;

/// One resident collection, mapped independently of other Figure primitives.
#[derive(Debug, Clone, Copy)]
pub struct FigureMarker {
    /// Full owner/slot/generation identity in the borrowed scene.
    pub handle: MarkerHandle,
    /// Data-to-display mapping; target size remains the Figure's physical size.
    pub transform: LinearTransform,
}

/// Marker authority supplied only to draw_figure_with_markers.
/// Every request must occur exactly once in the Figure item order.
pub struct FigureMarkers<'a> {
    /// Rust-owned points and authoritative revisions.
    pub scene: &'a MarkerScene,
    /// Marker(i) indexes this slice; handles must be unique.
    pub requests: &'a [FigureMarker],
}
