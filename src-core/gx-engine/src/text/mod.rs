//! CPU text measurement and shaping service (GX-T1).
//!
//! One [`TextService`] owns the only `cosmic-text` `FontSystem`, the fixed
//! font database, the bounded shape cache and the bounded raster cache. The
//! module hides every third-party type: callers receive GX types, `Arc`
//! handles and plain numbers.
//!
//! ```text
//! FontManifest (fixed files, SHA-256, fallback order)
//!                       ↓  TextService::new (once per session)
//!   FontSystem + fontdb (no OS font scan, no OS default fonts)
//!                       ↓  measure / layout
//!   ShapeCache (bounded, keyed by every real shaping input)
//!                       ↓  Arc<ShapedText>
//!   normalized glyphs + TextMetrics (advance, ink, baseline)
//! ```
//!
//! # Units and coordinate conventions
//!
//! | quantity | unit | note |
//! |---|---|---|
//! | [`TextStyle::font_size_pt`] | typographic points | converted once |
//! | [`TextStyle::dpi`] | dots per inch | `physical_px = pt * dpi / 72` |
//! | [`TextMetrics`] fields | physical pixels | GX display space |
//! | [`GlyphPlacement::x`], [`GlyphPlacement::y`] | physical pixels | baseline-relative |
//!
//! GX display space is bottom-left origin with `+Y` up. Cosmic layout is
//! top-left origin with `+Y` down, so the adapter negates Y exactly once (see
//! [`glyph`]). Baselines are reported on the GX side; ascent is positive
//! above the baseline and descent is positive below it.
//!
//! # Scope of this stage
//!
//! Implemented: fixed font manifest with SHA-256 verification and license
//! records, controlled fallback order, bounded shape cache with hit/miss/
//! eviction counters, normalized glyph output, advance and ink metrics,
//! baseline/ascent/descent, subpixel bucket reporting and a bounded raster
//! cache.
//!
//! Explicitly absent: GPU text, glyph atlases, rotation, line breaking beyond
//! the single-line label path, and any renderer integration. Those belong to
//! T3 and later stages.

mod cache;
mod error;
mod fonts;
mod glyph;
mod metrics;
mod numeric;
mod raster;
mod rotation;
mod scientific;
pub use rotation::TextRotation;
pub mod line_layout;
mod service;
mod types;
pub mod wrapping;

pub use cache::{ShapeCacheStats, ShapeCacheStatus};
pub use error::TextError;
pub use fonts::{FontFaceRecord, FontManifest, FontRole, ResolvedFonts};
pub use glyph::{GlyphInk, GlyphPlacement, ShapedText, SubpixelBucket};
pub use metrics::{InkBounds, TextMetrics};
pub use numeric::{
    MAX_FAST_GLYPHS, NumericEligibility, NumericRefusal, eligibility as numeric_eligibility,
    is_numeric_char,
};
pub use raster::{
    CacheFlags, DEFAULT_MAX_RASTER_PIXELS, FaceId, RasterCacheStats, RasterImage, RasterKey,
    RasterStatus,
};
pub use scientific::{
    ScientificError, ScientificExpression, ScientificFamily, ScientificFontBindings,
    ScientificGlyph, ScientificLayout, ScientificMetric, ScientificParameters,
};
pub use service::{
    DEFAULT_RASTER_BYTES, DEFAULT_SHAPE_CAPACITY, LayoutOutput, TextLimits, TextService,
};
pub use types::{FontKey, ShapeKey, ShapeSource, StyleKey, TextStyle, TextWrap};
