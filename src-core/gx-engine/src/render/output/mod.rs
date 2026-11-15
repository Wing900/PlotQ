//! Shared final-colour contract for text, surface, offscreen and export.
//!
//! The single truth now lives in [`crate::render::core::target`]: the format,
//! alpha representation and sample-count contract in `contract`, the clear
//! encoding in `clear`, the export boundary in `export` and the text blend
//! convention in `text_blend`. This module keeps the historical
//! `render::output` import paths compiling during the core/primitives
//! decoupling; the facade cleanup batch deletes it.
//!
//! The ordered route resolves into one `Rgba8Unorm` texture holding
//! sRGB-encoded **premultiplied** bytes. Text blends over it with glyphon's
//! fixed `ALPHA_BLENDING`, the window bridge presents it and the export path
//! demultiplies exactly once at [`straight_rgba`].

pub use crate::render::core::target::contract::{
    COLOR_FORMAT, DEFAULT_REPRESENTATION, ColorRepresentation, FinalColorTarget, SAMPLE_COUNT,
};
pub use crate::render::core::target::{
    ExportMode, OutputError, TextBlend, TextColorSpace, encoded_clear, straight_rgba,
    straight_texel,
};
