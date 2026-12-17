//! Device-independent drawing models and optional GPU rendering for PlotQ.
//!
//! The `gpu` feature enables render targets, primitive preparation, GPU
//! resource management and drawing. The `text` feature enables text services.

pub mod draw;
pub mod geometry;
pub mod interaction;
pub mod model;
#[cfg(feature = "gpu")]
pub mod render;
pub mod solve;
#[cfg(feature = "text")]
pub mod text;
