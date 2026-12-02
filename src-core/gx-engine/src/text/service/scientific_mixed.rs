//! Mixed math/plain segments resolved through the Figure's existing font database.
use super::*;
use crate::text::scientific::{
    self, ScientificError, ScientificFamily, ScientificGlyph, ScientificLayout, ScientificMetric,
    boxes::{BoxGlyph, FractionPolicy, MathBox},
    composition::{Policy, Resources},
    font_bindings::ScientificFontBindings,
    font_selection,
    metrics::{Metrics as GlyphMetrics, NumericFace},
    syntax::{self, FontRole},
};

struct ResourceGlyph {
    glyph: ScientificGlyph,
    role: FontRole,
}
struct FontResources<'a> {
    service: &'a mut TextService,
    bindings: &'a ScientificFontBindings,
    family: ScientificFamily,
    style: TextStyle,
}
impl FontResources<'_> {
    fn font(&mut self, position: usize) -> Result<(Arc<cosmic_text::Font>, u32), ScientificError> {
        let record = self
            .service
            .fonts
            .faces()
            .get(position)
            .ok_or(ScientificError::UnsupportedFont)?;
        let index = record.face_index;
        let weight = record.weight;
        let id = self
            .service
            .fonts
            .declared_face_id(position)
            .ok_or(ScientificError::UnsupportedFont)?;
        let font = self
            .service
            .fonts
            .system_mut()
            .get_font(id, Weight(weight))
            .ok_or(ScientificError::UnsupportedFont)?;
        Ok((font, index))
    }
    fn attempt(
        &mut self,
        family: ScientificFamily,
        role: FontRole,
        character: char,
        command: Option<&str>,
    ) -> Result<Option<(usize, char, GlyphMetrics)>, ScientificError> {
        let selection = font_selection::select(family, role, character, command);
        let mut position = self
            .bindings
            .position(family, selection.role)
            .ok_or(ScientificError::UnsupportedFont)?;
        let mut code = selection.codepoint;
        if self
            .service
            .fonts
            .faces()
            .get(position)
            .is_some_and(|face| face.family == "cmr10")
            && let Some(mapped) = match code {
                215 => Some(163),
                8722 => Some(161),
                _ => None,
            }
        {
            position = self
                .bindings
                .position(ScientificFamily::ComputerModern, "cmsy10")
                .ok_or(ScientificError::UnsupportedFont)?;
            code = mapped;
        }
        let character = char::from_u32(code).ok_or(ScientificError::UnsupportedFont)?;
        let (font, index) = self.font(position)?;
        match NumericFace::new(font.data(), index, self.style)?.glyph(character) {
            Ok(metrics) => Ok(Some((position, character, metrics))),
            Err(ScientificError::UnsupportedFont) => Ok(None),
            Err(error) => Err(error),
        }
    }
    fn resolve(
        &mut self,
        family: ScientificFamily,
        role: FontRole,
        character: char,
        command: Option<&str>,
    ) -> Result<(usize, char, GlyphMetrics), ScientificError> {
        if let Some(found) = self.attempt(family, role, character, command)? {
            return Ok(found);
        }
        let fallback = match family {
            ScientificFamily::ComputerModern => Some(ScientificFamily::Stix),
            ScientificFamily::DejaVuSans => Some(ScientificFamily::StixSans),
            ScientificFamily::DejaVuSerif => Some(ScientificFamily::Stix),
            ScientificFamily::Custom => self.bindings.fallback,
            ScientificFamily::Stix | ScientificFamily::StixSans => None,
        };
        if let Some(fallback) = fallback {
            let role = if family != ScientificFamily::ComputerModern
                && matches!(
                    fallback,
                    ScientificFamily::Stix | ScientificFamily::StixSans
                )
                && matches!(role, FontRole::Normal | FontRole::Italic)
            {
                FontRole::Roman
            } else {
                role
            };
            return self.resolve(fallback, role, character, command);
        }
        if matches!(family, ScientificFamily::Stix | ScientificFamily::StixSans)
            && matches!(role, FontRole::Normal | FontRole::Italic)
            && let Some(found) = self.attempt(family, FontRole::Roman, character, command)?
        {
            return Ok(found);
        }
        let position = self
            .bindings
            .position(family, "rm")
            .ok_or(ScientificError::UnsupportedFont)?;
        let (font, index) = self.font(position)?;
        let face = NumericFace::new(font.data(), index, self.style)?;
        let metrics = match face.glyph('¤') {
            Ok(metrics) => metrics,
            Err(ScientificError::UnsupportedFont) => face.glyph_id(0)?,
            Err(error) => return Err(error),
        };
        Ok((position, '¤', metrics))
    }
}
impl Resources for FontResources<'_> {
    type Glyph = ResourceGlyph;
    type Error = ScientificError;
    fn glyph(
        &mut self,
        role: FontRole,
        character: char,
        command: Option<&'static str>,
    ) -> Result<MathBox<ResourceGlyph>, ScientificError> {
        let (position, character, metrics) = self.resolve(self.family, role, character, command)?;
        Ok(MathBox {
            width: metrics.advance,
            height: metrics.height,
            depth: metrics.depth,
            glyphs: vec![BoxGlyph {
                resource: ResourceGlyph {
                    role,
                    glyph: ScientificGlyph {
                        character,
                        glyph_id: metrics.glyph,
                        font_size_pt: self.style.font_size_pt,
                        x: 0.,
                        y: 0.,
                        face_index: position,
                    },
                },
                origin: [0., 0.],
                scale: 1.,
            }],
            rules: vec![],
        })
    }
    fn kern(
        &mut self,
        left: &ResourceGlyph,
        right: &ResourceGlyph,
    ) -> Result<f64, ScientificError> {
        if left.role != right.role {
            return Ok(0.);
        }
        let (font, index) = self.font(left.glyph.face_index)?;
        Ok(NumericFace::new(font.data(), index, self.style)?
            .kerning(left.glyph.glyph_id, right.glyph.glyph_id))
    }
}

impl TextService {
    /// Evaluate the restricted mixed numeric/unit grammar with declared font roles.
    pub fn layout_scientific_resources(
        &mut self,
        text: &str,
        style: TextStyle,
        family: ScientificFamily,
        candidates: &[(usize, char)],
        bindings: &ScientificFontBindings,
    ) -> Result<ScientificLayout, ScientificError> {
        match self.layout_scientific_candidates(text, style, family, candidates) {
            Err(ScientificError::UnsupportedSyntax) => {}
            result => return result,
        }
        let parameters = self.scientific_parameters(style, family, candidates)?;
        let mut resources = FontResources {
            service: self,
            bindings,
            family,
            style,
        };
        let role = bindings.default;
        let resolve = |metric: ScientificMetric,
                       height: bool,
                       resources: &mut FontResources<'_>|
         -> Result<f64, ScientificError> {
            Ok(match metric {
                ScientificMetric::Em(ratio) => ratio * style.physical_px(),
                ScientificMetric::Pixels(px) => px,
                ScientificMetric::Glyph(ch) => {
                    let product = resources.glyph(role, ch, None)?;
                    if height {
                        product.height
                    } else {
                        product.width
                    }
                }
            })
        };
        let x_height = resolve(parameters.x_height, true, &mut resources)?;
        let quad = resolve(parameters.quad, false, &mut resources)?;
        let (numerator, denominator) = match family {
            ScientificFamily::DejaVuSans => (0.7753142857142857, 0.6857142857142857),
            ScientificFamily::DejaVuSerif => (0.8168880526810912, 0.7224835371589841),
            ScientificFamily::Stix | ScientificFamily::StixSans => {
                (0.9422222222222222, 0.8333333333333334)
            }
            ScientificFamily::ComputerModern => (0.9144749374266286, 0.8009214344253217),
            ScientificFamily::Custom => (1.5, 1.1),
        };
        let axis = if family == ScientificFamily::Custom {
            let minus = resources.glyph(role, '−', None)?;
            (minus.height - minus.depth) / 2.
        } else {
            style.physical_px() / 4.
        };
        let policy = Policy {
            quad,
            x_height,
            sup1: parameters.sup1,
            delta: parameters.delta,
            script_space: parameters.script_space,
            physical_size: style.physical_px(),
            fraction: FractionPolicy {
                thickness: style.physical_px() / 16.,
                axis,
                x_height,
                numerator,
                denominator,
            },
        };
        let mut document = MathBox::empty(0.);
        for span in syntax::spans(text)? {
            let product = if span.math {
                scientific::composition::compose(
                    &syntax::Expression::parse(span.text)?,
                    role,
                    policy,
                    &mut resources,
                )?
            } else {
                let mut plain = MathBox::empty(0.);
                let mut chars = span.text.chars().peekable();
                while let Some(mut ch) = chars.next() {
                    if ch == '\\' && chars.peek() == Some(&'$') {
                        chars.next();
                        ch = '$';
                    }
                    let glyph = resources.glyph(FontRole::Default, ch, None)?;
                    if let (Some(left), Some(right)) = (plain.glyphs.last(), glyph.glyphs.first()) {
                        plain.width += resources.kern(&left.resource, &right.resource)?;
                    }
                    plain.append(glyph)?;
                }
                plain
            };
            document.append(product)?;
        }
        let document = document.finish()?;
        let mut glyphs = Vec::new();
        glyphs
            .try_reserve_exact(document.glyphs.len())
            .map_err(|_| ScientificError::Allocation)?;
        for item in document.glyphs {
            let mut glyph = item.resource.glyph;
            glyph.font_size_pt *= item.scale;
            glyph.x = item.origin[0];
            glyph.y = item.origin[1];
            glyphs.push(glyph);
        }
        Ok(ScientificLayout {
            width: document.width,
            height: document.height + document.depth,
            depth: document.depth,
            glyphs,
            rules: document.rules.into_iter().map(|r| r.0).collect(),
        })
    }
}
