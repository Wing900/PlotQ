//! Target-storage contracts for the render routes.
//!
//! `contract` is the single truth for format, alpha representation, sample
//! count and the final-target description. `clear` owns the background clear
//! encoding, `export` owns the premultiplied-to-straight boundary and
//! `text_blend` owns the text compositing convention. All are leaf modules:
//! they depend on wgpu and crate-neutral types only.

mod clear;
pub mod contract;
mod export;
mod text_blend;

pub use clear::encoded_clear;
pub use contract::{
    COLOR_FORMAT, DEFAULT_REPRESENTATION, SAMPLE_COUNT, ColorRepresentation, FinalColorTarget,
};
pub use export::{ExportMode, OutputError, straight_rgba, straight_texel};
pub use text_blend::{TextBlend, TextColorSpace};
