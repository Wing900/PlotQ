use super::ScientificError;
use crate::text::TextStyle;

#[derive(Clone, Copy)]
pub(crate) struct Metrics {
    pub glyph: u16,
    pub advance: f64,
    pub height: f64,
    pub depth: f64,
}

/// A borrowed face from the existing verified TextService database. Metrics
/// reproduce the unhinted FreeType 26.6 box and 16.16 linear-advance policy.
pub(crate) struct NumericFace<'a> {
    face: ttf_parser::Face<'a>,
    scale: f64,
    ppem: f64,
}

impl<'a> NumericFace<'a> {
    pub fn new(data: &'a [u8], index: u32, style: TextStyle) -> Result<Self, ScientificError> {
        let face =
            ttf_parser::Face::parse(data, index).map_err(|_| ScientificError::UnsupportedFont)?;
        if !style.is_valid() || !style.physical_px().is_finite() {
            return Err(ScientificError::NumericLimit);
        }
        // FT_Set_Char_Size receives truncated 26.6 point size and integer DPI;
        // the effective character height is clamped to at least one point.
        let character_size = (style.font_size_pt * 64.0).trunc().max(64.0);
        let resolution = style.dpi.trunc();
        let resolution = if resolution == 0.0 { 72.0 } else { resolution };
        if character_size > i32::MAX as f64 || resolution > u32::MAX as f64 {
            return Err(ScientificError::NumericLimit);
        }
        let pixels_64 = (character_size * resolution / 72.0).round();
        let scale = (pixels_64 * 65536.0 / f64::from(face.units_per_em())).round();
        if !scale.is_finite() || scale > i32::MAX as f64 {
            return Err(ScientificError::NumericLimit);
        }
        Ok(Self {
            face,
            scale,
            ppem: (pixels_64 / 64.0).round(),
        })
    }

    pub fn advance(&self, ch: char) -> Result<f64, ScientificError> {
        let glyph = if ch == '\0' {
            ttf_parser::GlyphId(0)
        } else {
            self.face
                .glyph_index(ch)
                .ok_or(ScientificError::UnsupportedFont)?
        };
        let advance = self
            .face
            .glyph_hor_advance(glyph)
            .ok_or(ScientificError::UnsupportedFont)?;
        Ok((f64::from(advance) * self.scale / 64.0).round() / 65536.0)
    }

    pub fn glyph(&self, ch: char) -> Result<Metrics, ScientificError> {
        // U+0000 is an explicit metrics-only .notdef request used after the
        // upstream custom-font dummy-symbol lookup also misses its glyph.
        let glyph = if ch == '\0' {
            ttf_parser::GlyphId(0)
        } else {
            self.face
                .glyph_index(ch)
                .ok_or(ScientificError::UnsupportedFont)?
        };
        self.glyph_id(glyph.0)
    }

    pub(crate) fn glyph_id(&self, id: u16) -> Result<Metrics, ScientificError> {
        let glyph = ttf_parser::GlyphId(id);
        if id >= self.face.number_of_glyphs() {
            return Err(ScientificError::UnsupportedFont);
        }
        let advance = self
            .face
            .glyph_hor_advance(glyph)
            .ok_or(ScientificError::UnsupportedFont)?;
        let bounds = self.face.glyph_bounding_box(glyph);
        let (top, bottom) = if let Some(bounds) = bounds {
            (bounds.y_max, bounds.y_min)
        } else {
            (0, 0)
        };
        let fixed = |value: i16| (f64::from(value) * self.scale / 65536.0).round() / 64.0;
        let top = fixed(top);
        let bottom = fixed(bottom);
        Ok(Metrics {
            glyph: glyph.0,
            advance: (f64::from(advance) * self.scale / 64.0).round() / 65536.0,
            height: top,
            depth: -bottom,
        })
    }
    /// FreeType DEFAULT kerning includes small-ppem compensation and rounding.
    pub(crate) fn kerning(&self, left: u16, right: u16) -> f64 {
        let mut units = 0_i32;
        if let Some(table) = self.face.tables().kern {
            for subtable in table.subtables {
                if subtable.horizontal
                    && !subtable.variable
                    && !subtable.has_cross_stream
                    && let Some(value) = subtable
                        .glyphs_kerning(ttf_parser::GlyphId(left), ttf_parser::GlyphId(right))
                {
                    units += i32::from(value);
                }
            }
        }
        let mut value = (f64::from(units) * self.scale / 65536.).round();
        if self.ppem < 25. {
            value = (value * self.ppem / 25.).round();
        }
        ((value + 32.) / 64.).floor()
    }
}
