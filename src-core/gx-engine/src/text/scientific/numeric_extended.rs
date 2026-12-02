//! Expanded numeric mathdefault grammar using shared box geometry.
use super::boxes::{BoxError, BoxGlyph, FractionPolicy, MathBox};
use super::composition::{Policy, Resources};
use super::metrics::NumericFace;
use super::syntax::{Expression, FontRole};
use super::{
    ScientificError, ScientificFamily, ScientificGlyph, ScientificLayout, ScientificMetric,
    ScientificParameters,
};
use crate::text::TextStyle;

struct NumericResources<'a> {
    face: NumericFace<'a>,
    size: f64,
}
impl Resources for NumericResources<'_> {
    type Glyph = ScientificGlyph;
    type Error = ScientificError;
    fn glyph(
        &mut self,
        role: FontRole,
        ch: char,
        _command: Option<&'static str>,
    ) -> Result<MathBox<ScientificGlyph>, ScientificError> {
        if role != FontRole::Default
            || !(ch.is_ascii_digit() || matches!(ch, '.' | '+' | '−' | '×' | '⋅'))
        {
            return Err(ScientificError::UnsupportedSyntax);
        }
        let m = self.face.glyph(ch)?;
        Ok(MathBox {
            width: m.advance,
            height: m.height,
            depth: m.depth,
            glyphs: vec![BoxGlyph {
                resource: ScientificGlyph {
                    character: ch,
                    glyph_id: m.glyph,
                    font_size_pt: self.size,
                    x: 0.,
                    y: 0.,
                    face_index: 0,
                },
                origin: [0., 0.],
                scale: 1.,
            }],
            rules: vec![],
        })
    }
    fn kern(
        &mut self,
        left: &ScientificGlyph,
        right: &ScientificGlyph,
    ) -> Result<f64, ScientificError> {
        Ok(self.face.kerning(left.glyph_id, right.glyph_id))
    }
}

pub(crate) fn layout(
    data: &[u8],
    index: u32,
    text: &str,
    style: TextStyle,
    family: ScientificFamily,
    parameters: ScientificParameters,
) -> Result<ScientificLayout, ScientificError> {
    if !text.starts_with(r"$\mathdefault{") || !text.ends_with("}$") {
        return Err(ScientificError::UnsupportedSyntax);
    }
    let spans = super::syntax::spans(text)?;
    let math = spans
        .iter()
        .find(|span| span.math)
        .ok_or(ScientificError::UnsupportedSyntax)?;
    let expression = Expression::parse(math.text)?;
    let face = NumericFace::new(data, index, style)?;
    let metric = |metric: ScientificMetric, height: bool| -> Result<f64, ScientificError> {
        Ok(match metric {
            ScientificMetric::Em(ratio) => ratio * style.physical_px(),
            ScientificMetric::Pixels(px) => px,
            ScientificMetric::Glyph(ch) => {
                let m = face.glyph(ch)?;
                if height { m.height } else { m.advance }
            }
        })
    };
    let x_height = metric(parameters.x_height, true)?;
    let quad = metric(parameters.quad, false)?;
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
        let minus = face.glyph('−')?;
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
    let product = super::composition::compose(
        &expression,
        FontRole::Normal,
        policy,
        &mut NumericResources {
            face,
            size: style.font_size_pt,
        },
    )?
    .finish()?;
    let mut glyphs = Vec::new();
    glyphs
        .try_reserve_exact(product.glyphs.len())
        .map_err(|_| ScientificError::Allocation)?;
    for glyph in product.glyphs {
        let mut resource = glyph.resource;
        resource.font_size_pt *= glyph.scale;
        resource.x = glyph.origin[0];
        resource.y = glyph.origin[1];
        glyphs.push(resource);
    }
    Ok(ScientificLayout {
        width: product.width,
        height: product.height + product.depth,
        depth: product.depth,
        glyphs,
        rules: product.rules.into_iter().map(|rule| rule.0).collect(),
    })
}

impl From<BoxError> for ScientificError {
    fn from(error: BoxError) -> Self {
        match error {
            BoxError::Allocation => Self::Allocation,
            BoxError::NonFinite => Self::NumericLimit,
        }
    }
}
impl From<super::syntax::SyntaxError> for ScientificError {
    fn from(error: super::syntax::SyntaxError) -> Self {
        match error {
            super::syntax::SyntaxError::Allocation => Self::Allocation,
            super::syntax::SyntaxError::Unsupported => Self::UnsupportedSyntax,
        }
    }
}
