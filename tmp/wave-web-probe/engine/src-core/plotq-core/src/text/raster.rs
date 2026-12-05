//! Bounded glyph raster cache.
//!
//! The raster cache stores `swash` alpha bitmaps keyed by the exact inputs
//! that change the bitmap: face, glyph, physical size, subpixel bucket and
//! raster flags. Color is not part of the key; the caller applies color when
//! it draws the mask.
//!
//! Capacity is a byte budget over the stored `width * height` masks. When the
//! budget is exceeded the least recently inserted bitmap is dropped and
//! counted. A single bitmap larger than the whole budget is rejected with
//! [`TextError::RasterBudget`] instead of silently evicting everything else.

use std::collections::{HashMap, VecDeque};

use cosmic_text::fontdb;
use cosmic_text::{CacheKey, CacheKeyFlags, FontSystem, SwashContent, SwashImage};

use super::error::TextError;
use super::glyph::SubpixelBucket;

/// Largest bitmap accepted by default, in pixels.
pub const DEFAULT_MAX_RASTER_PIXELS: u64 = 1 << 20;

/// Font database id of a loaded face.
pub type FaceId = fontdb::ID;

/// Raster flags of one bitmap request.
pub type CacheFlags = CacheKeyFlags;

/// Outcome of one raster request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterStatus {
    /// The bitmap was already resident.
    Hit,
    /// The bitmap was rasterized and inserted.
    Miss,
    /// The bitmap was rasterized, inserted and one entry was evicted.
    MissEvicted,
}

/// Cumulative counters of the raster cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RasterCacheStats {
    /// Requests answered from the cache.
    pub hits: u64,
    /// Requests that rasterized a bitmap.
    pub misses: u64,
    /// Bitmaps dropped because the byte budget was full.
    pub evictions: u64,
    /// Bytes currently held by resident bitmaps.
    pub resident_bytes: u64,
    /// Number of resident bitmaps.
    pub resident: usize,
}

impl RasterCacheStats {
    /// Fraction of requests answered without rasterizing, or `None` before
    /// any request.
    pub fn hit_rate(&self) -> Option<f64> {
        let total = self.hits + self.misses;
        (total > 0).then(|| self.hits as f64 / total as f64)
    }
}

/// One rasterized glyph mask.
///
/// `data` holds one alpha byte per pixel, row 0 at the top. `left` and `top`
/// are the bitmap's offset from the glyph origin in the rasterizer's
/// top-left convention, exactly as `swash` reports them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterImage {
    /// Bitmap width in pixels.
    pub width: u32,
    /// Bitmap height in pixels.
    pub height: u32,
    /// Horizontal offset of the bitmap's left edge from the glyph origin.
    pub left: i32,
    /// Vertical offset of the bitmap's top edge from the glyph origin,
    /// positive upward in PlotQ convention.
    pub top: i32,
    /// One alpha byte per pixel, row-major from the top row.
    pub data: Vec<u8>,
}

impl RasterImage {
    /// Pixels in the bitmap.
    pub fn pixels(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// Identity of one rasterized bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RasterKey {
    /// Font database id of the face.
    pub face: fontdb::ID,
    /// Glyph index inside the face.
    pub glyph_id: u16,
    /// Physical font size in pixels, as raw `f32` bits.
    pub font_size_bits: u32,
    /// Font weight in the OpenType `usWeightClass` scale.
    pub weight: u16,
    /// Horizontal subpixel bucket.
    pub x_bucket: SubpixelBucket,
    /// Vertical subpixel bucket.
    pub y_bucket: SubpixelBucket,
    /// Raster flags (hinting, synthetic italic, pixel font).
    pub flags: u32,
}

impl RasterKey {
    /// Build a key from the parts a layout already carries.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        face: fontdb::ID,
        glyph_id: u16,
        font_size_px: f32,
        weight: fontdb::Weight,
        x_bucket: SubpixelBucket,
        y_bucket: SubpixelBucket,
        flags: CacheKeyFlags,
    ) -> Self {
        Self {
            face,
            glyph_id,
            font_size_bits: font_size_px.to_bits(),
            weight: weight.0,
            x_bucket,
            y_bucket,
            flags: flags.bits(),
        }
    }

    fn cache_key(self) -> CacheKey {
        CacheKey {
            font_id: self.face,
            glyph_id: self.glyph_id,
            font_size_bits: self.font_size_bits,
            x_bin: bucket_bin(self.x_bucket),
            y_bin: bucket_bin(self.y_bucket),
            font_weight: fontdb::Weight(self.weight),
            flags: CacheKeyFlags::from_bits_truncate(self.flags),
        }
    }
}

fn bucket_bin(bucket: SubpixelBucket) -> cosmic_text::SubpixelBin {
    match bucket {
        SubpixelBucket::Zero => cosmic_text::SubpixelBin::Zero,
        SubpixelBucket::Quarter => cosmic_text::SubpixelBin::One,
        SubpixelBucket::Half => cosmic_text::SubpixelBin::Two,
        SubpixelBucket::ThreeQuarter => cosmic_text::SubpixelBin::Three,
    }
}

/// Bounded bitmap cache.
pub(crate) struct RasterCache {
    byte_budget: u64,
    max_pixels: u64,
    entries: HashMap<RasterKey, RasterImage>,
    order: VecDeque<RasterKey>,
    resident_bytes: u64,
    stats: RasterCacheStats,
}

impl std::fmt::Debug for RasterCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RasterCache")
            .field("byte_budget", &self.byte_budget)
            .field("resident", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl RasterCache {
    /// Create a cache with a byte budget and a per-bitmap pixel limit.
    pub(crate) fn new(byte_budget: u64, max_pixels: u64) -> Self {
        Self {
            byte_budget: byte_budget.max(1),
            max_pixels: max_pixels.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
            resident_bytes: 0,
            stats: RasterCacheStats::default(),
        }
    }

    /// Cumulative counters.
    pub(crate) fn stats(&self) -> RasterCacheStats {
        RasterCacheStats {
            resident_bytes: self.resident_bytes,
            resident: self.entries.len(),
            ..self.stats
        }
    }

    /// Rasterize and insert a bitmap, or return the resident one.
    ///
    /// # Errors
    ///
    /// - [`TextError::RasterBudget`] when the bitmap exceeds the per-image
    ///   pixel limit.
    /// - [`TextError::UnknownGlyph`] when the face has no such glyph.
    pub(crate) fn get_or_insert(
        &mut self,
        system: &mut FontSystem,
        key: RasterKey,
    ) -> Result<(&RasterImage, RasterStatus), TextError> {
        if self.entries.contains_key(&key) {
            self.stats.hits += 1;
            let image = self.entries.get(&key).ok_or(TextError::UnknownGlyph {
                face: format!("{:?}", key.face),
                glyph_id: key.glyph_id,
            })?;
            return Ok((image, RasterStatus::Hit));
        }

        let image = self.rasterize(system, key)?;
        let bytes = image.pixels();
        if bytes > self.max_pixels {
            return Err(TextError::RasterBudget {
                width: image.width,
                height: image.height,
                limit: self.max_pixels,
            });
        }

        let mut status = RasterStatus::Miss;
        while self.resident_bytes + bytes > self.byte_budget {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(dropped) = self.entries.remove(&oldest) {
                self.resident_bytes = self.resident_bytes.saturating_sub(dropped.pixels());
                self.stats.evictions += 1;
                status = RasterStatus::MissEvicted;
            }
        }

        self.stats.misses += 1;
        self.resident_bytes += bytes;
        self.order.push_back(key);
        self.entries.insert(key, image);
        let stored = self.entries.get(&key).ok_or(TextError::UnknownGlyph {
            face: format!("{:?}", key.face),
            glyph_id: key.glyph_id,
        })?;
        Ok((stored, status))
    }

    fn rasterize(
        &mut self,
        system: &mut FontSystem,
        key: RasterKey,
    ) -> Result<RasterImage, TextError> {
        let cache_key = key.cache_key();
        let image: SwashImage = system
            .get_font(cache_key.font_id, cache_key.font_weight)
            .and_then(|font| {
                // Mirror cosmic's own rasterisation exactly, including the
                // variable weight axis. Without the axis the scaler uses the
                // default instance and the bitmap differs by an edge row: 11
                // rows here against 10 through glyphon for `I` at 10 pt, which
                // is the whole of the T3 row offset.
                let variable_width = font
                    .as_swash()
                    .variations()
                    .find_by_tag(swash::Tag::from_be_bytes(*b"wght"));
                let mut context = swash::scale::ScaleContext::new();
                let mut builder = context
                    .builder(font.as_swash())
                    .size(f32::from_bits(cache_key.font_size_bits))
                    .hint(!cache_key.flags.contains(CacheKeyFlags::DISABLE_HINTING));
                if let Some(variation) = variable_width {
                    builder = builder.normalized_coords(
                        font.as_swash().variations().normalized_coords([(
                            swash::Tag::from_be_bytes(*b"wght"),
                            f32::from(cache_key.font_weight.0)
                                .clamp(variation.min_value(), variation.max_value()),
                        )]),
                    );
                }
                let mut scaler = builder.build();
                let offset = swash::zeno::Vector::new(
                    cache_key.x_bin.as_float(),
                    cache_key.y_bin.as_float(),
                );
                swash::scale::Render::new(&[
                    swash::scale::Source::ColorOutline(0),
                    swash::scale::Source::ColorBitmap(swash::scale::StrikeWith::BestFit),
                    swash::scale::Source::Outline,
                ])
                .format(swash::zeno::Format::Alpha)
                .offset(offset)
                .render(&mut scaler, cache_key.glyph_id)
            })
            .ok_or_else(|| TextError::UnknownGlyph {
                face: format!("{:?}", cache_key.font_id),
                glyph_id: cache_key.glyph_id,
            })?;

        if image.content != SwashContent::Mask {
            return Err(TextError::UnknownGlyph {
                face: format!("{:?}", cache_key.font_id),
                glyph_id: cache_key.glyph_id,
            });
        }

        Ok(RasterImage {
            width: image.placement.width,
            height: image.placement.height,
            left: image.placement.left,
            top: image.placement.top,
            data: image.data,
        })
    }

    /// Drop every bitmap; counters are kept.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.resident_bytes = 0;
    }
}
