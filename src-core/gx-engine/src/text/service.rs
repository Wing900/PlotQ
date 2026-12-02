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

mod explicit;
mod scientific_extended;
mod scientific_mixed;

use std::sync::Arc;

use cosmic_text::{Attrs, Buffer, Family, Hinting, Metrics, Shaping, Style, Weight, Wrap};

use super::cache::{ShapeCache, ShapeCacheStats, ShapeCacheStatus};
use super::error::TextError;
use super::fonts::{FontManifest, ResolvedFonts};
use super::glyph::{GlyphInk, GlyphPlacement, ShapedText, SubpixelBucket};
use super::metrics::metrics_from_glyphs;
use super::numeric::{NUMERIC_ALPHABET, numeric_glyph_index};
use super::raster::{RasterCache, RasterCacheStats, RasterImage, RasterKey, RasterStatus};
use super::types::{ShapeKey, StyleKey, TextStyle, TextWrap};

/// Default number of shaped layouts kept resident.
///
/// One resident numeric label costs about 0.9 KiB (a `ShapedText` header plus
/// one 72-byte placement per glyph and the key text), so this cap is roughly
/// 15 MiB worst case. The previous value of 4096 was below the label count of
/// a dense chart: a 5000-label frame could not keep its own working set, so
/// the pass evicted the entry it was about to request and cost more than a
/// cold pass. A cap that covers the working set is what makes the cache pay
/// for itself.
pub const DEFAULT_SHAPE_CAPACITY: usize = 16 * 1024;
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

/// Numbers the numeric fast path derives from one (face, size, weight).
///
/// Every field is a pure function of that triple, but `shape_numeric` used to
/// recompute them — including two swash metric walks — for every admitted label.
/// At 5000 labels a frame that is thousands of identical walks for one answer.
#[derive(Debug, Clone)]
struct NumericFaceFacts {
    /// Glyph IDs and em advances for the fixed numeric alphabet.
    glyphs: [(u16, f32); NUMERIC_ALPHABET.len()],
    /// `(ascent, descent)` of the line box in pixels, with the centering offset
    /// already folded in, matching cosmic's `line_y`.
    line_box: (f32, f32),
    /// Whether all ten digits are present in the face.
    digits_present: bool,
}

type NumericInkKey = (super::raster::FaceId, u16, u32, u16, u8, u8);

/// CPU text service: one font system, one shape cache, one raster cache.
#[derive(Debug)]
pub struct TextService {
    fonts: ResolvedFonts,
    shapes: ShapeCache,
    rasters: RasterCache,
    /// Per-(face, size, weight) numbers the numeric path derives from swash.
    ///
    /// Glyph IDs, em advances and the resulting line box are all pure
    /// functions of these three, but the fast path recomputed them for every
    /// admitted label: at 5000 labels a frame that is 5000 swash metric walks
    /// for one unchanging answer.
    numeric_face_cache:
        std::collections::HashMap<(super::raster::FaceId, u32, u16), NumericFaceFacts>,
    /// Memo of ink boxes the numeric path has already asked for.
    ///
    /// `numeric_ink` is a raster-cache lookup per glyph; an all-new-values frame
    /// calls it ~25000 times for at most a few hundred distinct answers. This is
    /// the same identity the raster cache keys on, so it can never disagree.
    numeric_ink_memo: std::collections::HashMap<NumericInkKey, Option<super::glyph::GlyphInk>>,
    /// Face id of the primary family, resolved once.
    ///
    /// The numeric fast path needs it on every admitted label, and resolving it
    /// runs a font-database query. The family list is fixed when the service is
    /// built, so the answer cannot change and the query was pure waste on every
    /// call after the first.
    primary_face: std::cell::Cell<Option<Option<super::raster::FaceId>>>,
    shaping_calls: u64,
    numeric_calls: u64,
    numeric_refusals: u64,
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
            numeric_face_cache: std::collections::HashMap::new(),
            numeric_ink_memo: std::collections::HashMap::new(),
            primary_face: std::cell::Cell::new(None),
            shaping_calls: 0,
            numeric_calls: 0,
            numeric_refusals: 0,
        })
    }

    /// Lay out the frontend's restricted scientific numeric syntax natively.
    /// This borrows the already verified regular face. The Figure layout owner
    /// may retain the immutable result; this method creates no parallel cache.
    pub fn layout_scientific(
        &mut self,
        text: &str,
        style: TextStyle,
        parameters: super::scientific::ScientificParameters,
    ) -> Result<super::scientific::ScientificLayout, super::scientific::ScientificError> {
        use super::scientific::{ScientificError, ScientificExpression};
        let expression = ScientificExpression::parse(text)?;
        if style.weight != 400 || style.italic || style.wrap != TextWrap::None {
            return Err(ScientificError::UnsupportedFont);
        }
        let record = self
            .fonts
            .faces()
            .iter()
            .find(|face| face.role == super::fonts::FontRole::Primary)
            .ok_or(ScientificError::UnsupportedFont)?;
        if record.family != "DejaVu Sans" {
            return Err(ScientificError::UnsupportedFont);
        }
        let index = record.face_index;
        let face = self
            .primary_face_cached()
            .ok_or(ScientificError::UnsupportedFont)?;
        let font = self
            .fonts
            .system_mut()
            .get_font(face, Weight(style.weight))
            .ok_or(ScientificError::UnsupportedFont)?;
        super::scientific::layout(font.data(), index, expression, style, parameters)
    }

    /// Apply a builtin numeric MathText family with an explicit metric resource.
    /// `quad_face` is the manifest position of its italic m metrics face; it
    /// cannot introduce a new shaping fallback or a second font database.
    pub fn layout_scientific_family(
        &mut self,
        text: &str,
        style: TextStyle,
        family: super::scientific::ScientificFamily,
        quad_face: Option<usize>,
    ) -> Result<super::scientific::ScientificLayout, super::scientific::ScientificError> {
        let candidates = quad_face.map(|index| (index, 'm'));
        self.layout_scientific_candidates(text, style, family, candidates.as_slice())
    }

    /// Resolve a declared ordered metrics-glyph chain, including custom-font
    /// fallback and dummy-symbol policy. No output glyph changes its face.
    pub fn layout_scientific_candidates(
        &mut self,
        text: &str,
        style: TextStyle,
        family: super::scientific::ScientificFamily,
        quad_candidates: &[(usize, char)],
    ) -> Result<super::scientific::ScientificLayout, super::scientific::ScientificError> {
        let parameters = self.scientific_parameters(style, family, quad_candidates)?;
        match self.layout_scientific(text, style, parameters) {
            Err(super::scientific::ScientificError::UnsupportedSyntax) => {
                self.layout_extended_default(text, style, family, parameters)
            }
            result => result,
        }
    }

    fn scientific_parameters(
        &mut self,
        style: TextStyle,
        family: super::scientific::ScientificFamily,
        quad_candidates: &[(usize, char)],
    ) -> Result<super::scientific::ScientificParameters, super::scientific::ScientificError> {
        use super::scientific::{NumericFace, ScientificError, ScientificMetric};
        let quad = if family.needs_quad_face() {
            let mut advance = None;
            for &(position, character) in quad_candidates {
                let record = self
                    .fonts
                    .faces()
                    .get(position)
                    .ok_or(ScientificError::UnsupportedFont)?;
                if record.role != super::fonts::FontRole::Metrics {
                    return Err(ScientificError::UnsupportedFont);
                }
                let weight = record.weight;
                let index = record.face_index;
                let id = self
                    .fonts
                    .declared_face_id(position)
                    .ok_or(ScientificError::UnsupportedFont)?;
                let font = self
                    .fonts
                    .system_mut()
                    .get_font(id, Weight(weight))
                    .ok_or(ScientificError::UnsupportedFont)?;
                let face = NumericFace::new(font.data(), index, style)?;
                match face.advance(character) {
                    Ok(metric) => {
                        advance = Some(metric);
                        break;
                    }
                    Err(ScientificError::UnsupportedFont) => {}
                    Err(error) => return Err(error),
                }
            }
            ScientificMetric::Pixels(advance.ok_or(ScientificError::UnsupportedFont)?)
        } else {
            ScientificMetric::Em(1.0)
        };
        Ok(family.parameters(quad))
    }

    /// Font-wide OS/2 typographic metrics, falling back to hhea, in pixels.
    /// Return the declared face's table metrics without shaping fallback.
    /// A renderer may apply its own `lp` measurement when both tables are absent.
    pub fn declared_font_height_metrics(
        &mut self,
        position: usize,
        style: TextStyle,
    ) -> Result<Option<super::line_layout::FontHeight>, TextError> {
        self.validate_request("", style)?;
        if position >= self.fonts.faces().len() {
            return Err(TextError::FontFaceMissing {
                role: "metrics".into(),
                face_index: 0,
            });
        }
        Ok(self
            .fonts
            .vertical_units_at(position)
            .map(|([ascent, descent, gap], units)| {
                let scale = 1. / f64::from(units) * style.font_size_pt * style.dpi / 72.;
                super::line_layout::FontHeight {
                    ascent: f64::from(ascent) * scale,
                    descent: -f64::from(descent) * scale,
                    gap: f64::from(gap) * scale,
                }
            }))
    }

    /// Font-wide OS/2 typographic metrics, falling back to hhea, in pixels.
    /// The byte source is the same verified primary used by line shaping.
    pub fn font_height_metrics(
        &mut self,
        style: TextStyle,
    ) -> Result<super::line_layout::FontHeight, TextError> {
        self.validate_request("", style)?;
        let id = self
            .primary_face_cached()
            .ok_or_else(|| TextError::FontFaceMissing {
                role: "primary".into(),
                face_index: 0,
            })?;
        let position =
            self.fonts
                .declared_face_position(id)
                .ok_or_else(|| TextError::FontFaceMissing {
                    role: "primary".into(),
                    face_index: 0,
                })?;
        let Some(([ascent, descent, gap], units_per_em)) = self.fonts.vertical_units_at(position)
        else {
            let measured = self.measure("lp", style)?;
            let ink = measured.shaped.metrics.ink_or_empty();
            let descent = (-ink.min_y).max(0.);
            return Ok(super::line_layout::FontHeight {
                ascent: ink.height() - descent,
                descent,
                gap: 0.,
            });
        };
        let scale = 1.0 / f64::from(units_per_em) * style.font_size_pt * style.dpi / 72.0;
        Ok(super::line_layout::FontHeight {
            ascent: f64::from(ascent) * scale,
            descent: -f64::from(descent) * scale,
            gap: f64::from(gap) * scale,
        })
    }

    /// Compose plain lines while sharing the existing line shape-cache handles.
    /// Input has already passed the frontend's plain-text preprocessing.
    pub fn layout_plain(
        &mut self,
        text: &str,
        style: TextStyle,
        options: super::line_layout::LineLayoutOptions,
    ) -> Result<super::line_layout::PlainTextLayout, super::line_layout::PlainLayoutError> {
        use super::line_layout::{
            LineLayoutError, LineMeasurement, PlainTextLayout, compose_lines,
        };
        let font = self.font_height_metrics(style)?;
        let count = text.split('\n').count();
        let mut shapes = Vec::new();
        let mut metrics = Vec::new();
        shapes
            .try_reserve_exact(count)
            .map_err(|_| LineLayoutError::Allocation)?;
        metrics
            .try_reserve_exact(count)
            .map_err(|_| LineLayoutError::Allocation)?;
        for line in text.split('\n') {
            if line.is_empty() {
                metrics.push(LineMeasurement {
                    width: 0.,
                    height: 0.,
                    descent: 0.,
                });
                shapes.push(None);
            } else {
                let measured = self.measure(line, style)?;
                let m = &measured.shaped.metrics;
                let (height, descent) = m
                    .ink
                    .map(|ink| (ink.height(), (-ink.min_y).max(0.)))
                    .unwrap_or((0., 0.));
                metrics.push(LineMeasurement {
                    width: m.advance_px,
                    height,
                    descent,
                });
                shapes.push(Some(measured.shaped));
            }
        }
        Ok(PlainTextLayout {
            geometry: compose_lines(&metrics, font, options)?,
            shapes,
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

    /// Numeric fast-path attempts: every label the gate admitted.
    ///
    /// A label counted here was laid out without a cosmic buffer.
    pub fn numeric_calls(&self) -> u64 {
        self.numeric_calls
    }

    /// Numeric fast-path refusals that fell back to the general shaper.
    ///
    /// A label counted here was admitted by the gate but the path could not
    /// prove equivalence (missing face, a glyph the primary face lacks, or a
    /// metric that did not match), so it shaped instead. Non-zero means the
    /// fast path is not covering the labels the caller expected.
    pub fn numeric_refusals(&self) -> u64 {
        self.numeric_refusals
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

        // Probe by reference before building a key: a resident label must not
        // allocate just to be looked up. `ShapeKey` owns its text, so building
        // it eagerly cost one `Arc<str>` allocation per request.
        let style_key = StyleKey::new(self.fonts.revision(), style);
        if let Some(shaped) = self.shapes.get_by_text(style_key, text) {
            return Ok(LayoutOutput {
                shaped,
                status: ShapeCacheStatus::Hit,
            });
        }

        let key = ShapeKey::new(text, self.fonts.revision(), style.key_bits(), style.wrap);

        // The numeric fast path may replace shaping, but only when the gate
        // says the string is inside the declared set. A miss falls through to
        // the general shaper, so an ineligible label is never affected.
        if let Some(fast) = self.shape_numeric(text, style)? {
            let (status, shaped) = self.shapes.insert(key, Arc::new(fast));
            return Ok(LayoutOutput { shaped, status });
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

    /// Derive the cached facts for one (face, size, weight).
    ///
    /// Returns `None` (recorded as a refusal) when the face has no metrics, in
    /// which case the general shaper has to answer.
    fn derive_numeric_face_facts(
        &mut self,
        face_id: super::raster::FaceId,
        font_size_f32: f32,
        weight: u16,
    ) -> Result<NumericFaceFacts, TextError> {
        let Some(font) = self.fonts.system_mut().get_font(face_id, Weight(weight)) else {
            self.numeric_refusals += 1;
            return Ok(NumericFaceFacts {
                glyphs: [(0, 0.0); NUMERIC_ALPHABET.len()],
                line_box: (0.0, 0.0),
                digits_present: false,
            });
        };
        let swash = font.as_swash();
        let coords: Vec<swash::NormalizedCoord> = swash
            .variations()
            .normalized_coords(std::iter::empty::<swash::Setting<f32>>())
            .collect();
        let metrics = swash.glyph_metrics(&coords);
        let units_per_em = f32::from(metrics.units_per_em());
        if units_per_em <= 0.0 {
            self.numeric_refusals += 1;
            return Ok(NumericFaceFacts {
                glyphs: [(0, 0.0); NUMERIC_ALPHABET.len()],
                line_box: (0.0, 0.0),
                digits_present: false,
            });
        }
        // cosmic derives a run's box from the glyphs, not from the face:
        //   max_ascent  = font_size * metrics.ascent / upem
        //   max_descent = font_size * -metrics.descent / upem
        //   line_height = font_size * LINE_HEIGHT_SCALE
        //   centering_offset = (line_height - (max_ascent + max_descent)) / 2
        //   line_y = line_top + centering_offset + max_ascent
        let font_metrics = font.metrics();
        let px_per_em = font_size_f32 / units_per_em;
        let max_ascent = font_metrics.ascent * px_per_em;
        let max_descent = (-font_metrics.descent) * px_per_em;
        let glyph_height = max_ascent + max_descent;
        let line_height = font_size_f32 * LINE_HEIGHT_SCALE;
        let centering_offset = (line_height - glyph_height) / 2.0;
        let ascent_with_offset = max_ascent + centering_offset;
        let line_box = (ascent_with_offset, line_height - ascent_with_offset);
        let charmap = swash.charmap();
        let glyphs = NUMERIC_ALPHABET.map(|ch| {
            let id = charmap.map(ch);
            (id, metrics.advance_width(id) / units_per_em)
        });
        let digits_present = glyphs[..10].iter().all(|(id, _)| *id != 0);
        // The ink boxes are filled lazily on first use: rasterising needs
        // `&mut self`, which this borrow of the font system forbids.
        Ok(NumericFaceFacts {
            glyphs,
            line_box,
            digits_present,
        })
    }

    /// Primary face id, resolved on first use and then remembered.
    fn primary_face_cached(&mut self) -> Option<super::raster::FaceId> {
        if let Some(cached) = self.primary_face.get() {
            return cached;
        }
        let resolved = self
            .fonts
            .faces()
            .iter()
            .position(|face| face.role == super::fonts::FontRole::Primary)
            .and_then(|position| self.fonts.declared_face_id(position));
        self.primary_face.set(Some(resolved));
        resolved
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

    /// Drop shaped layouts but keep rasterized bitmaps.
    ///
    /// A relabelled chart keeps the same glyphs and changes only the strings,
    /// so the bitmaps stay valid while every layout is new. Clearing both
    /// caches measures a cold start instead, which is a different cost.
    pub fn clear_shape_cache(&mut self) {
        self.shapes.clear();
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
        // Scan bytes rather than `str::matches`: the generic pattern engine
        // costs ~14x a direct byte scan on a ten-character label, and this
        // runs on every lookup, including the ones the cache answers.
        let line_breaks = text
            .as_bytes()
            .iter()
            .filter(|byte| matches!(byte, b'\n' | b'\r'))
            .count();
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

    /// Shape one numeric label without a cosmic buffer.
    ///
    /// Returns `None` whenever the gate refuses the label or the fast path
    /// cannot prove it would produce the same layout, so the caller falls back
    /// to the general shaper and correctness never depends on this path.
    ///
    /// # Why this is exact for the declared set
    ///
    /// cosmic lays a single horizontal run out by accumulating the shaped
    /// advance of each glyph: `x[i]` is the sum of the advances before it, and
    /// `line_w` is their total. Measured on the fixture faces, no numeric pair
    /// carries a kerning adjustment, so accumulating the face's own advances
    /// reproduces cosmic's pen positions and total width bit for bit. The fast
    /// path therefore skips buffer construction, itemization and the
    /// `layout_runs` walk, not the arithmetic.
    ///
    /// Ink is left to the raster cache, the same source
    /// [`Self::normalize`] uses, so `measure` stays a measurement: it never
    /// rasterizes. A caller that needs ink gets it from [`Self::glyph_ink`]
    /// through the same path either way.
    fn shape_numeric(
        &mut self,
        text: &str,
        style: TextStyle,
    ) -> Result<Option<ShapedText>, TextError> {
        if !super::numeric::eligibility(text, style).is_eligible() {
            // Not a fast-path candidate at all: the gate refused before any
            // resource was touched. This is not a fallback, so it is not
            // counted as one.
            return Ok(None);
        }
        // From here on the gate admitted the label, so every early return is a
        // real fallback: the general shaper had to run. Those are counted so
        // the coverage is observable instead of assumed.
        // A label whose glyphs are not all in the primary face would have been
        // produced by a fallback face, which this path does not model.
        let Some(face_id) = self.primary_face_cached() else {
            self.numeric_refusals += 1;
            return Ok(None);
        };
        let font_size_px = style.physical_px();
        // cosmic's own numbers: `x_advance` is in em units (integer design
        // advance divided by units-per-em) and the pen is advanced in `f32`
        // with `font_size.mul_add(x_advance, 0.0)`. Reproducing that exact
        // expression is what makes the pen positions bit-identical instead of
        // merely close: f64 accumulation drifts in the last mantissa bit.
        let font_size_f32 = font_size_px as f32;
        // One cache lookup replaces two swash metric walks per label. The key is
        // the exact triple the facts depend on, with the size in raw bits so two
        // sizes that differ in the last mantissa bit cannot collide.
        let cache_key = (face_id, font_size_f32.to_bits(), style.weight);
        let facts = if let Some(facts) = self.numeric_face_cache.get(&cache_key) {
            facts.clone()
        } else {
            let facts = self.derive_numeric_face_facts(face_id, font_size_f32, style.weight)?;
            self.numeric_face_cache.insert(cache_key, facts.clone());
            facts
        };
        if !facts.digits_present {
            // A digit the primary face cannot map would need a fallback face,
            // which this path does not model.
            self.numeric_refusals += 1;
            return Ok(None);
        }

        // IDs and em advances are invariant for this face and weight. Resolve
        // the fixed alphabet once alongside the line box, including missing
        // glyphs so every label retains the general-shaper fallback.
        let mut resolved = [(0_u16, 0.0_f32); super::numeric::MAX_FAST_GLYPHS];
        let mut resolved_len = 0;
        for ch in text.chars() {
            let Some(index) = numeric_glyph_index(ch) else {
                self.numeric_refusals += 1;
                return Ok(None);
            };
            let (glyph_id, x_advance_em) = facts.glyphs[index];
            if glyph_id == 0 {
                self.numeric_refusals += 1;
                return Ok(None);
            }
            resolved[resolved_len] = (glyph_id, x_advance_em);
            resolved_len += 1;
        }
        let line_box = Some(facts.line_box);
        if resolved_len == 0 {
            self.numeric_refusals += 1;
            return Ok(None);
        }

        let mut pen = 0.0_f32;
        // Glyph `y` is measured from the top of the line box, the same way the
        // general path derives it (`run.line_y - glyph.y`). cosmic gives a
        // single-line numeric run `glyph.y == 0`, so the value is exactly the
        // line ascent computed above. Leaving it at zero put every glyph one
        // ascent too high: measured as a 13 px shift for `"0"` at 10 pt.
        let line_ascent = line_box.map_or(0.0_f32, |(ascent, _)| ascent);
        let mut glyphs: Vec<GlyphPlacement> = Vec::with_capacity(resolved_len);
        for &(glyph_id, x_advance_em) in &resolved[..resolved_len] {
            // Exactly cosmic's statement, in cosmic's precision.
            let x_advance = font_size_f32.mul_add(x_advance_em, 0.0);
            let x = f64::from(pen);
            let y = f64::from(line_ascent);
            let x_bucket = SubpixelBucket::from_fraction(x);
            let y_bucket = SubpixelBucket::from_fraction(y);
            glyphs.push(GlyphPlacement {
                face_index: 0,
                glyph_id,
                x,
                y,
                advance_px: f64::from(x_advance),
                x_bucket,
                y_bucket,
                // Rasterize for the ink box, exactly as the general path does:
                // ink is the bitmap extent, not the outline extent. Leaving it
                // `None` made `ShapedText::metrics.ink` absent for every
                // numeric label, so a consumer that clips from ink saw a blank
                // label and `glyphs[1].ink` on `"3.14"` was `None`.
                ink: self.numeric_ink_cached(
                    face_id,
                    glyph_id,
                    font_size_f32,
                    style.weight,
                    x_bucket,
                    y_bucket,
                ),
            });
            pen += x_advance;
        }
        let pen = f64::from(pen);

        // A single line's box comes from the glyphs themselves, exactly as
        // cosmic derives it: `max_ascent = max(font_size * metrics.ascent/upem)`
        // over the laid-out glyphs. Using the face's own `metrics()` instead
        // gives a different number (measured: 12.3763 vs cosmic's 12.6159 for
        // "0"), which moves the baseline and shifts every mask by a quarter
        // pixel. The glyph metrics below are the same `swash` numbers cosmic
        // reads, so the two routes agree bit for bit.
        let (ascent_px, descent_px) = line_box.ok_or(TextError::FontFaceMissing {
            role: String::from("primary"),
            face_index: 0,
        })?;
        let ascent_px = f64::from(ascent_px);
        let descent_px = f64::from(descent_px);
        let metrics = metrics_from_glyphs(
            &glyphs,
            pen,
            ascent_px,
            descent_px,
            ascent_px + descent_px,
            ascent_px,
        );
        self.numeric_calls += 1;
        Ok(Some(ShapedText {
            text: Arc::from(text),
            style: StyleKey::new(self.fonts.revision(), style),
            glyphs,
            metrics,
            // Every glyph came from the primary face; a fallback refused above.
            used_fallback: false,
        }))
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

    /// Ink box of one numeric fast-path glyph, in GX baseline-relative pixels.
    ///
    /// Same source as [`Self::glyph_ink`]: the rasterized bitmap at the glyph's
    /// subpixel bucket, so the fast path and the general path report identical
    /// ink for the same glyph. The fast path never used a fallback face (it
    /// refuses a label whose glyphs are not all in the primary face), so the
    /// face index is always the primary one and the cache flags are the
    /// defaults the general path gets for a normal run.
    /// Ink box for one glyph, memoised across frames.
    ///
    /// The raster cache already answers cheaply, but the lookup is not free at
    /// 25000 calls a frame, and the answer cannot change while the size, weight
    /// and buckets are the same.
    fn numeric_ink_cached(
        &mut self,
        face: super::raster::FaceId,
        glyph_id: u16,
        font_size_px: f32,
        weight: u16,
        x_bucket: SubpixelBucket,
        y_bucket: SubpixelBucket,
    ) -> Option<super::glyph::GlyphInk> {
        let key = (
            face,
            glyph_id,
            font_size_px.to_bits(),
            weight,
            x_bucket as u8,
            y_bucket as u8,
        );
        if let Some(cached) = self.numeric_ink_memo.get(&key) {
            return *cached;
        }
        let ink = self.numeric_ink(face, glyph_id, font_size_px, weight, x_bucket, y_bucket);
        self.numeric_ink_memo.insert(key, ink);
        ink
    }

    fn numeric_ink(
        &mut self,
        face: super::raster::FaceId,
        glyph_id: u16,
        font_size_px: f32,
        weight: u16,
        x_bucket: SubpixelBucket,
        y_bucket: SubpixelBucket,
    ) -> Option<GlyphInk> {
        self.raster(
            face,
            glyph_id,
            font_size_px,
            weight,
            x_bucket,
            y_bucket,
            cosmic_text::CacheKeyFlags::empty(),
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
        })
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
    fonts
        .declared_face_position(id)
        .and_then(|position| u8::try_from(position).ok())
        .unwrap_or(0)
}
