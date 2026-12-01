//! GPU primitives: each module prepares and encodes one artist family.
//!
//! A primitive owns its CPU preparation, its resident resources and its WGSL
//! encoding. It encodes into a pass a backend hands it; it never creates a
//! surface, never submits a queue, never reads back pixels and never maps a
//! buffer. Shared frame facilities (arena, uploads, counters, the target
//! contract) come from [`crate::render::core`].
//!
//! Primitives are horizontal peers: no primitive imports another.

#[cfg(feature = "gpu-fill")]
pub mod fill;
#[cfg(feature = "gpu-image")]
pub mod image;
#[cfg(feature = "gpu-marker")]
pub mod marker;
pub(crate) mod mesh3d;
#[cfg(any(feature = "gpu-fill", feature = "gpu-marker"))]
pub mod path_geometry;
/// Depthless rectangles used by typed Figure composition.
#[cfg(feature = "text")]
pub mod rect;
pub(crate) mod scatter3d;
pub mod stroke;
#[cfg(feature = "text")]
pub mod text;
