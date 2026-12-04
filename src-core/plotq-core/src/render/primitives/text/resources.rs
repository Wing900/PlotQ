//! Persistent glyphon resources.
//!
//! One `TextResources` lives for the renderer's whole lifetime and owns the
//! glyphon cache, atlas, renderer and viewport. Nothing here is rebuilt per
//! frame: a stable frame reuses every object in this struct.
//!
//! # Buffer cache key
//!
//! A cosmic `Buffer` is built for one string at one style. The cache key is
//! therefore the pair `(text, StyleKey)`, where the style key carries the
//! physical size, the weight, the italic flag, the wrap policy and the font
//! database revision. Keying on the string alone would let a 10 pt tick label
//! and a 14 pt title share one buffer, which is exactly the defect this key
//! exists to prevent.

use std::collections::{HashMap, HashSet};

use glyphon::{Buffer, Cache, SwashCache, TextAtlas, TextRenderer, Viewport};

use crate::text::StyleKey;

use super::error::TextRenderError;
use super::layout::TextAreaSpec;

/// Cache identity of one glyphon buffer: the label text plus its style.
pub type BufferKey = (String, StyleKey);

/// glyphon objects bound to one device, queue and target format.
pub struct TextResources {
    cache: Cache,
    swash: SwashCache,
    atlas: TextAtlas,
    renderer: TextRenderer,
    viewport: Viewport,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    buffers: HashMap<BufferKey, Buffer>,
    pub(super) rotated: super::rotation::RotatedGlyphTable,
}

impl std::fmt::Debug for TextResources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextResources")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("format", &self.format)
            .field("buffers", &self.buffers.len())
            .finish_non_exhaustive()
    }
}

impl TextResources {
    /// Create the glyphon objects for one target.
    ///
    /// `format` must be the format of the view the overlay draws into. The
    /// overlay draws after MSAA resolve, so the sample count is always one.
    ///
    /// # Errors
    ///
    /// Returns [`TextRenderError::SizeMismatch`] for a zero-sized target.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, TextRenderError> {
        if width == 0 || height == 0 {
            return Err(TextRenderError::SizeMismatch {
                overlay: width,
                target: height,
            });
        }
        let cache = Cache::new(device);
        // The atlas stores the authored sRGB glyph colour unchanged
        // (`ColorMode::Web`): the glyph source stays encoded straight and
        // glyphon's fixed ALPHA_BLENDING multiplies it by alpha in hardware,
        // writing the correct premultiplied result into the encoded
        // `Rgba8Unorm` final target. `ColorMode::Accurate` would decode the
        // colour to linear first and the consuming bridge would decode the
        // byte a second time.
        let mut atlas =
            TextAtlas::with_color_mode(device, queue, &cache, format, super::atlas_color_mode());
        let renderer =
            TextRenderer::new(&mut atlas, device, wgpu::MultisampleState::default(), None);
        let mut viewport = Viewport::new(device, &cache);
        viewport.update(queue, glyphon::Resolution { width, height });
        Ok(Self {
            cache,
            swash: SwashCache::new(),
            atlas,
            renderer,
            viewport,
            width,
            height,
            format,
            buffers: HashMap::new(),
            rotated: super::rotation::RotatedGlyphTable::default(),
        })
    }

    /// Target width in physical pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Target height in physical pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Target format the atlas was created for.
    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Resize the viewport after the target changed size.
    ///
    /// The atlas and renderer survive a resize; only the resolution uniform is
    /// rewritten. A stable frame performs no call here.
    pub fn resize(&mut self, queue: &wgpu::Queue, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        self.viewport
            .update(queue, glyphon::Resolution { width, height });
    }

    /// The pipeline/layout cache shared by glyphon objects.
    pub fn cache(&self) -> &Cache {
        &self.cache
    }

    /// The glyph raster cache glyphon's prepare fills.
    pub fn swash_cache_mut(&mut self) -> &mut SwashCache {
        &mut self.swash
    }

    /// The glyph atlas.
    pub fn atlas_mut(&mut self) -> &mut TextAtlas {
        &mut self.atlas
    }

    /// The atlas, read-only.
    pub fn atlas(&self) -> &TextAtlas {
        &self.atlas
    }

    /// The text renderer.
    pub fn renderer_mut(&mut self) -> &mut TextRenderer {
        &mut self.renderer
    }

    /// The text renderer, read-only.
    pub fn renderer(&self) -> &TextRenderer {
        &self.renderer
    }

    /// The viewport bound to this target size.
    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    /// Run glyphon's prepare with all resources borrowed at once.
    ///
    /// The fields are split here so a caller never holds two mutable borrows
    /// of this struct.
    ///
    /// # Errors
    ///
    /// Returns [`TextRenderError::Prepare`] when glyphon rejects the areas.
    pub fn prepare_areas<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        font_system: &mut cosmic_text::FontSystem,
        areas: impl IntoIterator<Item = glyphon::TextArea<'a>>,
    ) -> Result<(), TextRenderError> {
        self.renderer
            .prepare(
                device,
                queue,
                font_system,
                &mut self.atlas,
                &self.viewport,
                areas,
                &mut self.swash,
            )
            .map_err(|error| TextRenderError::Prepare(error.to_string()))
    }

    /// Number of cosmic buffers held for glyphon.
    pub fn buffer_count(&self) -> usize {
        self.buffers.len()
    }

    /// Whether a buffer for `text` at `style` is resident.
    pub fn has_buffer(&self, text: &str, style: StyleKey) -> bool {
        self.buffers.contains_key(&(text.to_string(), style))
    }

    /// Cache identities of every label that has no resident buffer yet.
    ///
    /// The caller builds these through the text service, then calls
    /// [`Self::insert_buffer`] and [`Self::prepare_cached`]. Splitting the two
    /// steps keeps the service borrow out of the prepare call.
    pub fn missing_buffers(&self, specs: &[TextAreaSpec]) -> Vec<BufferKey> {
        let mut seen: HashSet<BufferKey> = HashSet::new();
        let mut missing: Vec<BufferKey> = Vec::new();
        for spec in specs {
            let identity = spec.cache_identity();
            if !self.buffers.contains_key(&identity) && seen.insert(identity.clone()) {
                missing.push(identity);
            }
        }
        missing
    }

    /// Store a buffer built by the caller.
    ///
    /// The key must be the identity the buffer was built for. A second insert
    /// for the same identity replaces the first, so a rebuilt buffer never
    /// leaves a stale one behind.
    pub fn insert_buffer(&mut self, key: BufferKey, buffer: Buffer) {
        self.buffers.insert(key, buffer);
    }

    /// Drop every resident buffer.
    ///
    /// Call this after the font database revision changed or after a style
    /// change that should not keep the old buffers alive.
    pub fn clear_buffers(&mut self) {
        self.buffers.clear();
    }

    /// Run glyphon's prepare over the resident buffers for `specs`.
    ///
    /// Every label must already have a buffer for its own style key; a missing
    /// one is skipped rather than shaped here, so this call never reaches the
    /// text service. Each area draws inside its own `spec.bounds`: the
    /// full-target bounds for an unclipped label, or the glyphon `TextBounds`
    /// converted from the label's PlotQ clip rectangle (the only conversion, in
    /// [`super::clip`]).
    ///
    /// # Errors
    ///
    /// Returns [`TextRenderError::Prepare`] when glyphon rejects the areas.
    pub fn prepare_cached(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        font_system: &mut cosmic_text::FontSystem,
        specs: &[TextAreaSpec],
    ) -> Result<usize, TextRenderError> {
        let areas: Vec<glyphon::TextArea<'_>> = specs
            .iter()
            .filter_map(|spec| {
                let key = if spec.custom_glyphs.is_empty() {
                    spec.cache_identity()
                } else {
                    (String::new(), spec.style)
                };
                let buffer = self.buffers.get(&key)?;
                Some(glyphon::TextArea {
                    buffer,
                    left: spec.placement.left,
                    top: spec.placement.top,
                    scale: 1.0,
                    bounds: glyphon::TextBounds {
                        left: spec.bounds.left,
                        top: spec.bounds.top,
                        right: spec.bounds.right,
                        bottom: spec.bounds.bottom,
                    },
                    default_color: glyphon::Color::rgba(
                        spec.color[0],
                        spec.color[1],
                        spec.color[2],
                        spec.color[3],
                    ),
                    custom_glyphs: &spec.custom_glyphs,
                })
            })
            .collect();
        let skipped = specs.len().saturating_sub(areas.len());

        self.renderer
            .prepare_with_custom(
                device,
                queue,
                font_system,
                &mut self.atlas,
                &self.viewport,
                areas,
                &mut self.swash,
                |request| self.rotated.mask(request.id),
            )
            .map_err(|error| TextRenderError::Prepare(error.to_string()))?;
        Ok(skipped)
    }

    /// Trim atlas pages that no glyph references.
    ///
    /// Call this outside a measured frame endpoint: it may free pages and
    /// force the next frame to re-upload.
    pub fn trim_atlas(&mut self) {
        self.atlas.trim();
    }
}
