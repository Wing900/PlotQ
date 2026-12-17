//! Coordinate transforms, line previews and 3D calculations.

mod line_preview;
mod transform;

pub use line_preview::LinePreview;
pub use transform::{LinearTransform, TransformError};

pub mod camera3d;

pub mod scatter3d;
