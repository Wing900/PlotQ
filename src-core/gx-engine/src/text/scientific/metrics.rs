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
        Ok(Self { face, scale })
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
        let advance = self
            .face
            .glyph_hor_advance(glyph)
            .ok_or(ScientificError::UnsupportedFont)?;
        let bounds = self
            .face
            .glyph_bounding_box(glyph)
            .ok_or(ScientificError::UnsupportedFont)?;
        let fixed = |value: i16| (f64::from(value) * self.scale / 65536.0).round() / 64.0;
        let top = fixed(bounds.y_max);
        let bottom = fixed(bounds.y_min);
        Ok(Metrics {
            glyph: glyph.0,
            advance: (f64::from(advance) * self.scale / 64.0).round() / 65536.0,
            height: top,
            depth: -bottom,
        })
    }
}
