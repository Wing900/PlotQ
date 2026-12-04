//! T3 reference text baseline on the stock glyphon renderer.
//!
//! This module owns the GPU side of text: it takes layouts the CPU text
//! service already shaped, translates them into glyphon's pixel convention,
//! and draws them into the same target the curves use. It never shapes, never
//! locates ticks and never allocates atlas pages itself.
//!
//! # Coordinate convention
//!
//! PlotQ display pixels have their origin at the bottom-left with `+Y` up.
//! glyphon places a `TextArea` by its top-left corner with `+Y` down. The one
//! conversion lives in [`adapt`]:
//!
//! ```text
//! glyphon_top = target_height_px - gx_baseline_px - ascent_px
//! ```
//!
//! # Layer order
//!
//! Curves first, text second. The text pass loads the resolved color target
//! instead of clearing it, so the two never fight over the background.
//!
//! # Supported range
//!
//! Horizontal text at any physical size, weight, italic flag and color, with
//! one clip rectangle per label. Each label carries its own style key, so one
//! overlay may mix a 10 pt tick label with a 14 pt title. Rotation support
//! lives in the label-transform module; color glyphs are out of scope.

mod adapt;
#[cfg(feature = "gpu-text")]
mod batch;
mod clip;
#[cfg(feature = "gpu-text")]
mod encode;
mod error;
mod identity;
mod layout;
pub mod resident;
#[cfg(feature = "gpu-text")]
mod resources;
#[cfg(feature = "gpu-text")]
pub(crate) mod rotation;
mod stats;

/// Colour mode the atlas must use for this crate's final colour target.
///
/// The glyph colour arrives as authored sRGB-encoded straight bytes, so it
/// must stay encoded: `ColorMode::Web` stores the authored sRGB colour
/// unchanged and glyphon's fixed `ALPHA_BLENDING` multiplies the source by its
/// alpha in hardware, writing the correct premultiplied Source-over result
/// into the resolve. `ColorMode::Accurate` would decode it to linear and the
/// consuming bridge would decode the byte a second time. The choice is a
/// constructor argument, so it adds no pass and no per-frame work.
#[cfg(feature = "gpu-text")]
pub const fn atlas_color_mode() -> glyphon::ColorMode {
    glyphon::ColorMode::Web
}

pub use adapt::{GlyphonPlacement, physical_baseline_row, physical_row, snap_gx_row};
#[cfg(feature = "gpu-text")]
pub use batch::TextBatchTransaction;
pub use clip::{TextBounds, clip_to_bounds, full_target, is_empty as clip_is_empty};
#[cfg(feature = "gpu-text")]
pub use encode::TextOverlay;
pub use error::TextRenderError;
pub use identity::{
    AxisTextPlacement, BatchState, ClipRect, NamedLabelPlacement, PreparedTextBatch, RegistryError,
    TextBatchRequest, TextBatchStats, TextLabelId, TextLabelRegistry, TextLabelSpec,
    TickHorizontalAlign, TickLabelPlacement, TickVerticalAlign, resolve_pen_origin,
};
pub use layout::{TextAreaSpec, distinct_buffers, total_glyphs, validate_specs};
pub use resident::{
    AtlasError, AtlasSlot, AtlasStats, Chunk, DirtyRange, EncodeError, GlyphInstance, InFlightBatch,
    InstanceArena, LabelEntry, LabelRequest, LabelUniform, LabelUniformGpu, ResidentAtlas,
    ResidentGlyph, ResidentGlyphKey, ResidentGlyphRef, ResidentStore, ShelfPacker, StoreError,
    StoreStats, StoreUpdate, glyph_ref,
};
#[cfg(feature = "gpu-text")]
pub use resources::{BufferKey, TextResources};
pub use stats::TextRenderStats;
