//! The one text service: font system, shape cache and raster cache.
//!
//! [`TextService`] is created once per session. It owns the only
//! `cosmic-text` `FontSystem`; every measurement goes through it, so a label
//! measured twice with the same inputs never re-shapes.
//!
//! ```text
//! TextService::new(manifest, limits)
//!                       ↓
//!   measure(text, style) → Arc<ShapedText>   (shape cache)
//!   raster(glyph, style) → RasterImage       (raster cache)
//! ```
//!
//! # Layout product sharing
//!
//! `measure` returns an `Arc<ShapedText>` holding normalized glyphs. The same
//! handle is what a GPU text backend consumes, so the stock glyphon path and
//! the GX backend read one layout instead of shaping twice. The controlled
//! cosmic buffer used to produce it is kept in [`LayoutOutput`] for callers
//! that need the original `LayoutRun` (glyphon's `TextArea` does).
//!
//! # Cost
//!
//! A cache hit costs one hash lookup plus an `Arc` clone. A miss shapes the
//! string once, converts the glyph list to GX orientation and stores it. The
//! service never walks the glyph list on a hit.

use std::sync::Arc;

use cosmic_text::{Attrs, Buffer, Family, Hinting, Metrics, Shaping, Style, Weight, Wrap};

use super::cache::{ShapeCache, ShapeCacheStats, ShapeCacheStatus};
use super::error::TextError;
use super::fonts::{FontManifest, ResolvedFonts};
use super::glyph::{GlyphInk, GlyphPlacement, ShapedText, SubpixelBucket};
use super::metrics::metrics_from_glyphs;
use super::raster::{RasterCache, RasterCacheStats, RasterImage, RasterKey, RasterStatus};
use super::types::{ShapeKey, StyleKey, TextStyle, TextWrap};

/// Default number of shaped layouts kept resident.
pub const DEFAULT_SHAPE_CAPACITY: usize = 4096;
/// Default byte budget of the raster cache (16 MiB of alpha masks).
pub const DEFAULT_RASTER_BYTES: u64 = 16 * 1024 * 1024;

/// Capacity limits of one service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextLimits {
    /// Maximum resident shaped layouts.
    pub shape_capacity: usize,
    /// Byte budget of the glyph raster cache.
    pub raster_bytes: u64,
    /// Largest single bitmap, in pixels.
    pub max_raster_pixels: u64,
}

impl Default for TextLimits {
    fn default() -> Self {
        Self {
            shape_capacity: DEFAULT_SHAPE_CAPACITY,
            raster_bytes: DEFAULT_RASTER_BYTES,
            max_raster_pixels: super::raster::DEFAULT_MAX_RASTER_PIXELS,
        }
    }
}

/// Result of one measurement.
///
/// A hit clones the shared handle and nothing else, so repeated measurement of
/// the same label performs no shaping. The cosmic buffer that glyphon's
/// `TextArea` needs is built on demand by [`TextService::glyphon_buffer`].
pub struct LayoutOutput {
    /// Normalized layout shared with every consumer.
    pub shaped: Arc<ShapedText>,
    /// Cache status of this measurement.
    pub status: ShapeCacheStatus,
}

impl LayoutOutput {
    /// Glyph count of the shared layout.
    pub fn glyph_count(&self) -> usize {
        self.shaped.glyph_count()
    }
}

impl std::fmt::Debug for LayoutOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LayoutOutput")
            .field("status", &self.status)
            .field("glyphs", &self.shaped.glyph_count())
            .finish_non_exhaustive()
    }
}

/// CPU text service: one font system, one shape cache, one raster cache.
#[derive(Debug)]
pub struct TextService {
    fonts: ResolvedFonts,
    shapes: ShapeCache,
    rasters: RasterCache,
    shaping_calls: u64,
}

impl TextService {
    /// Create a service from a verified manifest.
    ///
    /// # Errors
    ///
    /// Returns the manifest, file and digest errors of
    /// [`ResolvedFonts::load`].
    pub fn new(manifest: &FontManifest, limits: TextLimits) -> Result<Self, TextError> {
        let fonts = ResolvedFonts::load(manifest)?;
        Ok(Self {
            fonts,
            shapes: ShapeCache::new(limits.shape_capacity),
            rasters: RasterCache::new(limits.raster_bytes, limits.max_raster_pixels),
            shaping_calls: 0,
        })
    }

    /// Font database revision used in every shape key.
    pub fn font_revision(&self) -> u64 {
        self.fonts.revision()
    }

    /// Stable key of one style under the current font database.
    ///
    /// This is the value a GPU text backend stores on each label so it can
    /// tell a 10 pt tick from a 14 pt title. It carries the physical size, the
    /// weight, the italic flag, the wrap policy and the database revision.
    pub fn style_key(&self, style: TextStyle) -> StyleKey {
        StyleKey::new(self.font_revision(), style)
    }

    /// Verified font records, in fallback order.
    pub fn fonts(&self) -> &[super::fonts::FontFaceRecord] {
        self.fonts.faces()
    }

    /// Shape cache counters.
    pub fn shape_stats(&self) -> ShapeCacheStats {
        self.shapes.stats()
    }

    /// Raster cache counters.
    pub fn raster_stats(&self) -> RasterCacheStats {
        self.rasters.stats()
    }

    /// Number of times the shaping engine ran in this process.
    ///
    /// Every call of [`Self::glyphon_buffer`] and every shape-cache miss
    /// increments this. A repeated [`Self::measure`] on a resident label
    /// leaves it unchanged, which is the proof that a hit performs no shaping.
    pub fn shaping_calls(&self) -> u64 {
        self.shaping_calls
    }

    /// Shape and measure one label.
    ///
    /// # Errors
    ///
    /// - [`TextError::InvalidFontSize`] for a non-finite or non-positive size
    ///   or DPI.
    /// - [`TextError::InvalidWrapWidth`] for a non-finite or non-positive
    ///   wrap width.
    /// - [`TextError::MultiLineText`] when the label contains a line break.
    pub fn measure(&mut self, text: &str, style: TextStyle) -> Result<LayoutOutput, TextError> {
        self.validate_request(text, style)?;

        let key = ShapeKey::new(text, self.fonts.revision(), style.key_bits(), style.wrap);
        if let Some(shaped) = self.shapes.get(&key) {
            return Ok(LayoutOutput {
                shaped,
                status: ShapeCacheStatus::Hit,
            });
        }

        let shaped = Arc::new(self.shape(text, style)?);
        let (status, shaped) = self.shapes.insert(key, shaped);
        Ok(LayoutOutput { shaped, status })
    }

    /// Shape and measure one label without building a layout output.
    ///
    /// This is the hot entry for axis labels: it returns only the shared
    /// handle and the cache status. A hit is one hash lookup plus an `Arc`
    /// clone; no shaping runs.
    pub fn measure_handle(
        &mut self,
        text: &str,
        style: TextStyle,
    ) -> Result<(Arc<ShapedText>, ShapeCacheStatus), TextError> {
        Ok(self.measure(text, style)?.into_handle())
    }

    /// Build the cosmic buffer glyphon's `TextArea` consumes.
    ///
    /// This is the only path that shapes for a GPU consumer. Call it once per
    /// `TextArea` and keep the buffer; `measure` never builds one, so a cache
    /// hit costs no shaping.
    ///
    /// # Errors
    ///
    /// Returns the validation errors of [`Self::measure`].
    pub fn glyphon_buffer(&mut self, text: &str, style: TextStyle) -> Result<Buffer, TextError> {
        self.validate_request(text, style)?;
        self.build_buffer(text, style)
    }

    /// Rasterize one glyph, or return the resident bitmap.
    ///
    /// # Errors
    ///
    /// - [`TextError::RasterBudget`] when the bitmap exceeds the per-image
    ///   pixel limit.
    /// - [`TextError::UnknownGlyph`] when the face has no such glyph.
    #[allow(clippy::too_many_arguments)]
    pub fn raster(
        &mut self,
        face: super::raster::FaceId,
        glyph_id: u16,
        font_size_px: f32,
        weight: u16,
        x_bucket: SubpixelBucket,
        y_bucket: SubpixelBucket,
        flags: super::raster::CacheFlags,
    ) -> Result<(RasterImage, RasterStatus), TextError> {
        let key = RasterKey::new(
            face,
            glyph_id,
            font_size_px,
            cosmic_text::fontdb::Weight(weight),
            x_bucket,
            y_bucket,
            flags,
        );
        let (image, status) = self.rasters.get_or_insert(self.fonts.system_mut(), key)?;
        Ok((image.clone(), status))
    }

    /// Database id of the loaded face for `family`.
    ///
    /// Returns `None` when the manifest does not declare that family, so a
    /// caller can never rasterize a face the service never verified.
    pub fn face_id_for_family(&mut self, family: &str) -> Option<super::raster::FaceId> {
        let database = self.fonts.system_mut().db_mut();
        let query = cosmic_text::fontdb::Query {
            families: &[cosmic_text::fontdb::Family::Name(family)],
            weight: cosmic_text::fontdb::Weight::NORMAL,
            stretch: cosmic_text::fontdb::Stretch::Normal,
            style: cosmic_text::fontdb::Style::Normal,
        };
        database.query(&query)
    }

    /// Database id of the face that actually shaped `glyph`.
    ///
    /// This is the authoritative mapping: it reads the id the shaper recorded
    /// on the glyph, so a caller never has to re-query by family and hope the
    /// answer matches. The id is valid for [`Self::raster`].
    pub fn face_id_of_glyph(&self, glyph: &super::glyph::GlyphPlacement) -> super::raster::FaceId {
        self.fonts.face_id_at(glyph.face_index)
    }

    /// Manifest position of the face that actually shaped `glyph`.
    ///
    /// This is the same index [`super::glyph::GlyphPlacement::face_index`]
    /// carries; it is exposed so a caller can label which family produced a
    /// glyph without re-deriving the mapping.
    pub fn face_position_of_glyph(&self, glyph: &super::glyph::GlyphPlacement) -> Option<usize> {
        let index = usize::from(glyph.face_index);
        (index < self.fonts.faces().len()).then_some(index)
    }

    /// Borrow the owned font system for a GPU renderer.
    ///
    /// glyphon's `prepare` needs `&mut FontSystem` to rasterize glyphs into its
    /// atlas. The service stays the only owner; this hands out a borrow for
    /// the duration of one prepare and nothing more.
    pub fn font_system_mut(&mut self) -> &mut cosmic_text::FontSystem {
        self.fonts.system_mut()
    }

    /// Drop every cached layout and bitmap.
    pub fn clear_caches(&mut self) {
        self.shapes.clear();
        self.rasters.clear();
    }

    fn validate_request(&self, text: &str, style: TextStyle) -> Result<(), TextError> {
        if !style.is_valid() {
            return Err(TextError::InvalidFontSize {
                font_size_pt: style.font_size_pt,
                dpi: style.dpi,
            });
        }
        if let TextWrap::Width { width_px } = style.wrap
            && (!width_px.is_finite() || width_px <= 0.0)
        {
            return Err(TextError::InvalidWrapWidth { width_px });
        }
        let line_breaks = text.matches(['\n', '\r']).count();
        if line_breaks > 0 {
            return Err(TextError::MultiLineText { line_breaks });
        }
        Ok(())
    }

    fn build_buffer(&mut self, text: &str, style: TextStyle) -> Result<Buffer, TextError> {
        self.shaping_calls += 1;
        let mut buffer = self.new_buffer(style);
        let attrs = self.attrs(style);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(self.fonts.system_mut(), false);
        Ok(buffer)
    }

    fn new_buffer(&self, style: TextStyle) -> Buffer {
        let font_size_px = style.physical_px() as f32;
        let metrics = Metrics::new(font_size_px, font_size_px * LINE_HEIGHT_SCALE);
        let mut buffer = Buffer::new_empty(metrics);
        buffer.set_wrap(match style.wrap {
            TextWrap::None => Wrap::None,
            TextWrap::Width { .. } => Wrap::WordOrGlyph,
        });
        buffer.set_hinting(Hinting::Disabled);
        buffer.set_size(
            match style.wrap {
                TextWrap::None => None,
                TextWrap::Width { width_px } => Some(width_px as f32),
            },
            None,
        );
        buffer
    }

    fn attrs(&self, style: TextStyle) -> Attrs<'_> {
        let family = match self.fonts.primary_family() {
            Some(name) => Family::Name(name),
            None => Family::SansSerif,
        };
        Attrs::new()
            .family(family)
            .weight(Weight(style.weight))
            .style(if style.italic {
                Style::Italic
            } else {
                Style::Normal
            })
    }

    fn shape(&mut self, text: &str, style: TextStyle) -> Result<ShapedText, TextError> {
        let buffer = self.build_buffer(text, style)?;
        self.normalize(&buffer, text, style)
    }

    fn normalize(
        &mut self,
        buffer: &Buffer,
        buffer_text: &str,
        style: TextStyle,
    ) -> Result<ShapedText, TextError> {
        let font_size_px = style.physical_px();
        let mut glyphs = Vec::new();
        let mut advance_px = 0.0_f64;
        let mut ascent_px = 0.0_f64;
        let mut descent_px = 0.0_f64;
        let mut line_height_px = 0.0_f64;
        let mut baseline_px = 0.0_f64;
        let mut used_fallback = false;
        let mut ink_cache: std::collections::HashMap<(u8, u16), Option<GlyphInk>> =
            std::collections::HashMap::new();

        for run in buffer.layout_runs() {
            advance_px = advance_px.max(f64::from(run.line_w));
            ascent_px = ascent_px.max(f64::from(run.line_y));
            descent_px = descent_px.max(f64::from(run.line_height - run.line_y));
            line_height_px = line_height_px.max(f64::from(run.line_height));
            baseline_px = f64::from(run.line_y);

            for glyph in run.glyphs {
                if !used_fallback && face_index_for(&self.fonts, glyph.font_id) != 0 {
                    used_fallback = true;
                }

                let x = f64::from(glyph.x);
                let y = f64::from(run.line_y) - f64::from(glyph.y);
                let x_bucket = SubpixelBucket::from_fraction(x);
                let y_bucket = SubpixelBucket::from_fraction(y);

                let ink = self.glyph_ink(&mut ink_cache, glyph, font_size_px);
                glyphs.push(GlyphPlacement {
                    face_index: face_index_for(&self.fonts, glyph.font_id),
                    glyph_id: glyph.glyph_id,
                    x,
                    y,
                    advance_px: f64::from(glyph.w),
                    x_bucket,
                    y_bucket,
                    ink,
                });
            }
        }

        // A layout with no glyph still has a defined line box: the font's
        // ascent and descent at this size, with the baseline at the ascent.
        // cosmic-text emits a placeholder run for an empty line with zero
        // ascent and descent, which would otherwise split the line height
        // evenly and place the baseline in the middle.
        if glyphs.is_empty() {
            let (font_ascent, font_descent) = self.font_line_box(style)?;
            ascent_px = font_ascent;
            descent_px = font_descent;
            baseline_px = font_ascent;
            line_height_px = font_ascent + font_descent;
        }

        let metrics = metrics_from_glyphs(
            &glyphs,
            advance_px,
            ascent_px,
            descent_px,
            line_height_px,
            baseline_px,
        );
        Ok(ShapedText {
            text: Arc::from(buffer_text),
            style: StyleKey::new(self.fonts.revision(), style),
            glyphs,
            metrics,
            used_fallback,
        })
    }
}

impl LayoutOutput {
    /// Split the measurement into the shared handle and the cache status.
    pub fn into_handle(self) -> (Arc<ShapedText>, ShapeCacheStatus) {
        (self.shaped, self.status)
    }
}

impl TextService {
    /// Font ascent and descent in physical pixels for the primary face.
    fn font_line_box(&mut self, style: TextStyle) -> Result<(f64, f64), TextError> {
        let family = self
            .fonts
            .primary_family()
            .map(str::to_owned)
            .ok_or_else(|| TextError::InvalidManifest {
                reason: "manifest declares no primary face".to_string(),
            })?;
        let face = self
            .face_id_for_family(&family)
            .ok_or_else(|| TextError::FontFaceMissing {
                role: family.clone(),
                face_index: 0,
            })?;
        let font = self
            .fonts
            .system_mut()
            .get_font(face, cosmic_text::Weight(style.weight))
            .ok_or(TextError::FontFaceMissing {
                role: family,
                face_index: 0,
            })?;
        let metrics = font.metrics();
        let scale = style.physical_px() / f64::from(metrics.units_per_em);
        Ok((
            f64::from(metrics.ascent) * scale,
            (-f64::from(metrics.descent)).max(0.0) * scale,
        ))
    }

    /// Ink box of one glyph, in GX baseline-relative pixels.
    ///
    /// The bitmap is rasterized at the glyph's subpixel bucket and cached, so
    /// a repeated label reuses the bitmap and this lookup. Ink is the
    /// rasterized extent, not the outline extent: subpixel binning can move
    /// the bitmap edge by up to half a pixel.
    fn glyph_ink(
        &mut self,
        cache: &mut std::collections::HashMap<(u8, u16), Option<GlyphInk>>,
        glyph: &cosmic_text::LayoutGlyph,
        font_size_px: f64,
    ) -> Option<GlyphInk> {
        let face = face_index_for(&self.fonts, glyph.font_id);
        let key = (face, glyph.glyph_id);
        if let Some(cached) = cache.get(&key) {
            return *cached;
        }

        let x_bucket = SubpixelBucket::from_fraction(f64::from(glyph.x));
        let y_bucket = SubpixelBucket::from_fraction(f64::from(glyph.y));
        let ink = self
            .raster(
                glyph.font_id,
                glyph.glyph_id,
                font_size_px as f32,
                glyph.font_weight.0,
                x_bucket,
                y_bucket,
                glyph.cache_key_flags,
            )
            .ok()
            .filter(|(image, _)| image.width > 0 && image.height > 0)
            .map(|(image, _)| {
                let left = f64::from(image.left);
                let top = f64::from(image.top);
                GlyphInk {
                    min_x: left,
                    min_y: top - f64::from(image.height),
                    max_x: left + f64::from(image.width),
                    max_y: top,
                }
            });
        cache.insert(key, ink);
        ink
    }
}

/// Multiplier applied to the physical size to obtain the line box height.
///
/// Cosmic defaults to `font_size` for the line height. Labels use a slightly
/// larger box so descenders and accents are not clipped by a caller that
/// sizes a text area from `line_height_px`.
const LINE_HEIGHT_SCALE: f32 = 1.2;

fn face_index_for(fonts: &ResolvedFonts, id: cosmic_text::fontdb::ID) -> u8 {
    let Some(info) = fonts.face_info(id) else {
        return 0;
    };
    let index = info.index;
    fonts
        .faces()
        .iter()
        .position(|face| {
            face.face_index == index && info.families.iter().any(|(name, _)| name == &face.family)
        })
        .map_or(0, |position| position as u8)
}
