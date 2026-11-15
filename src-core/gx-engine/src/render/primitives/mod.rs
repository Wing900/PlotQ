//! GPU primitives: each module prepares and encodes one artist family.
//!
//! A primitive owns its CPU preparation, its resident resources and its WGSL
//! encoding. It encodes into a pass a backend hands it; it never creates a
//! surface, never submits a queue, never reads back pixels and never maps a
//! buffer. Shared frame facilities (arena, uploads, counters, the target
//! contract) come from [`crate::render::core`].
//!
//! Primitives are horizontal peers: no primitive imports another.

pub mod stroke;
#[cfg(feature = "gpu-text")]
pub mod text;
