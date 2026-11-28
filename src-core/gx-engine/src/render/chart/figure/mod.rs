//! Typed painter-ordered Figure descriptions; no GPU resources or submission.
#[cfg(feature = "gpu-marker")]
mod markers;
mod prepare;
#[cfg(feature = "gpu-marker")]
pub use markers::{FigureMarker, FigureMarkers};
mod types;
pub use types::{FigureFrame, FigureFrameReceipt, FigureItem, FigurePrimitive, FigureRect};
