//! Counters of the reference text path.
//!
//! Every field is either counted directly by this module or left as
//! [`Option::None`] when the stock glyphon API cannot observe it. A guessed
//! number would be worse than a missing one: the T3 report separates observed
//! values from unobserved ones.

/// Work reported by one overlay draw.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextRenderStats {
    /// Text areas submitted to glyphon.
    pub areas: usize,
    /// Layout glyphs across every area.
    pub glyphs: usize,
    /// `TextRenderer::prepare` calls.
    pub prepare_calls: u64,
    /// `TextRenderer::render` calls.
    pub render_calls: u64,
    /// Render passes opened for text.
    pub passes: u64,
    /// Atlas grow/trim calls observed through the public API.
    ///
    /// `TextAtlas` exposes no grow counter, so this stays `None` until a
    /// supported observation point exists.
    pub atlas_grows: Option<u64>,
    /// Bytes uploaded to the glyph atlas.
    ///
    /// The atlas keeps its textures private, so this stays `None`.
    pub atlas_upload_bytes: Option<u64>,
    /// Atlas texture bytes resident after the last draw.
    ///
    /// Private in stock glyphon; `None` here.
    pub atlas_resident_bytes: Option<u64>,
    /// Shaping calls the shared text service performed for this overlay.
    ///
    /// A stable frame must report the same value as the previous frame.
    pub shaping_calls: u64,
    /// Cosmic buffers built during this prepare.
    ///
    /// Zero on a stable frame: every label already has a resident buffer.
    pub buffers_built: u64,
    /// Cosmic buffers resident after this prepare.
    ///
    /// One per distinct `(text, style)` pair, so a chart with 10 pt ticks and
    /// a 14 pt title reports the title as its own buffer.
    pub distinct_buffers: usize,
}

impl TextRenderStats {
    /// Whether the atlas counters are observable with the stock API.
    pub const ATLAS_OBSERVABLE: bool = false;

    /// Record one prepared overlay.
    pub fn record_prepare(&mut self, areas: usize, glyphs: usize) {
        self.areas = areas;
        self.glyphs = glyphs;
        self.prepare_calls += 1;
    }

    /// Record one encoded pass.
    pub fn record_render(&mut self) {
        self.render_calls += 1;
        self.passes += 1;
    }
}
