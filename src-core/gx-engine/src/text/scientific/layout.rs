use super::{ScientificError, ScientificExpression, metrics::NumericFace};
use crate::text::TextStyle;

/// Explicit source of a MathText layout metric, resolved by the native owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScientificMetric {
    /// Multiple of the requested (unquantized) physical em size.
    Em(f64),
    /// Physical pixels supplied by another declared metrics face.
    Pixels(f64),
    /// Use the bound face's glyph; advance for quad, bearing height for x-height.
    Glyph(char),
}

/// Math-font-family policy, independent of the regular glyph face.
///
/// Default values reproduce DejaVuSansFontConstants. Other supported math font
/// families supply their constants and metric-face results explicitly; this
/// prevents regular glyph identity from silently selecting the wrong policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScientificParameters {
    /// X-height source.
    pub x_height: ScientificMetric,
    /// Quad-space source, used by binary operators and punctuation.
    pub quad: ScientificMetric,
    /// Extra horizontal space after a superscript, in x-height units.
    pub script_space: f64,
    /// Horizontal superscript offset, in x-height units before shrinking.
    pub delta: f64,
    /// Minimum superscript raise, in x-height units.
    pub sup1: f64,
}

impl Default for ScientificParameters {
    fn default() -> Self {
        Self {
            x_height: ScientificMetric::Em(1120.0 / 2048.0),
            quad: ScientificMetric::Glyph('m'),
            script_space: 0.05,
            delta: 0.025,
            sup1: 845.824 / 1120.0,
        }
    }
}

/// One regular-font glyph, in the vector parser's upward-Y coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScientificGlyph {
    /// Exact glyph resource position in the verified TextService manifest.
    pub face_index: usize,
    /// Unicode character, with ASCII hyphen normalized to U+2212.
    pub character: char,
    /// Glyph index in the bound face.
    pub glyph_id: u16,
    /// Requested typographic points (superscripts multiply this by 0.7).
    pub font_size_pt: f64,
    /// Horizontal pen origin in physical pixels.
    pub x: f64,
    /// Upward-Y origin above the vector parser baseline.
    pub y: f64,
}

/// Complete numeric box product; ownership/caching belongs to the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct ScientificLayout {
    /// Native rule rectangles as left, bottom, width, height in physical pixels.
    pub rules: Vec<[f64; 4]>,
    /// Ceiling of the mathematical box width.
    pub width: f64,
    /// Ceiled height above baseline plus ceiled depth below it.
    pub height: f64,
    /// Ceiled depth below the baseline.
    pub depth: f64,
    /// Positioned glyphs in source order; no rectangles are emitted.
    pub glyphs: Vec<ScientificGlyph>,
}

#[derive(Default)]
struct BoxMetrics {
    width: f64,
    height: f64,
    depth: f64,
}

pub(crate) fn layout(
    data: &[u8],
    index: u32,
    expression: ScientificExpression<'_>,
    style: TextStyle,
    parameters: ScientificParameters,
) -> Result<ScientificLayout, ScientificError> {
    let face = NumericFace::new(data, index, style)?;
    let resolve = |metric: ScientificMetric, height: bool| -> Result<f64, ScientificError> {
        let value = match metric {
            ScientificMetric::Em(ratio) => ratio * style.physical_px(),
            ScientificMetric::Pixels(pixels) => pixels,
            ScientificMetric::Glyph(ch) => {
                let m = face.glyph(ch)?;
                if height { m.height } else { m.advance }
            }
        };
        if !value.is_finite() || (height && value <= 0.0) {
            Err(ScientificError::NumericLimit)
        } else {
            Ok(value)
        }
    };
    let x_height = resolve(parameters.x_height, true)?;
    let quad = resolve(parameters.quad, false)?;
    if [parameters.script_space, parameters.delta, parameters.sup1]
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err(ScientificError::NumericLimit);
    }
    let mut glyphs = Vec::new();
    let count = expression
        .coefficient
        .chars()
        .count()
        .checked_add(
            expression
                .multiplied_base
                .map_or(0, |text| text.chars().count() + 1),
        )
        .and_then(|count| {
            count.checked_add(expression.exponent.map_or(0, |text| text.chars().count()))
        })
        .ok_or(ScientificError::Allocation)?;
    glyphs
        .try_reserve_exact(count)
        .map_err(|_| ScientificError::Allocation)?;
    let mut base = run(
        expression.coefficient,
        &face,
        quad,
        style.font_size_pt,
        0.0,
        &mut glyphs,
    )?;
    if let Some(multiplied) = expression.multiplied_base {
        let multiply = face.glyph('\u{00d7}')?;
        base.width += quad * 0.2;
        glyphs.push(ScientificGlyph {
            face_index: 0,
            character: '\u{00d7}',
            glyph_id: multiply.glyph,
            font_size_pt: style.font_size_pt,
            x: base.width,
            y: 0.0,
        });
        base.width += multiply.advance + quad * 0.2;
        base.height = base.height.max(multiply.height);
        base.depth = base.depth.max(multiply.depth);
        let right = run(
            multiplied,
            &face,
            quad,
            style.font_size_pt,
            base.width,
            &mut glyphs,
        )?;
        base.width += right.width;
        base.height = base.height.max(right.height);
        base.depth = base.depth.max(right.depth);
    }
    if let Some(exponent) = expression.exponent {
        let first_script = glyphs.len();
        let script = run(exponent, &face, quad, style.font_size_pt, 0.0, &mut glyphs)?;
        let rise = (parameters.sup1 * x_height).max(script.depth * 0.7 + x_height / 4.0);
        let script_x = base.width + parameters.delta * x_height * 0.7;
        for glyph in &mut glyphs[first_script..] {
            glyph.x = script_x + glyph.x * 0.7;
            glyph.y = rise;
            glyph.font_size_pt *= 0.7;
        }
        base.width +=
            (parameters.delta * x_height + script.width) * 0.7 + parameters.script_space * x_height;
        base.height = base.height.max(script.height * 0.7 + rise);
        base.depth = base.depth.max(script.depth * 0.7 - rise);
    }
    let top = base.height.ceil();
    let shift = top - base.height;
    for glyph in &mut glyphs {
        glyph.y += shift;
    }
    let depth = base.depth.ceil();
    if ![base.width, base.height, base.depth]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(ScientificError::NumericLimit);
    }
    Ok(ScientificLayout {
        rules: Vec::new(),
        width: base.width.ceil(),
        height: top + depth,
        depth,
        glyphs,
    })
}

fn run(
    text: &str,
    face: &NumericFace<'_>,
    quad: f64,
    size: f64,
    origin: f64,
    glyphs: &mut Vec<ScientificGlyph>,
) -> Result<BoxMetrics, ScientificError> {
    let mut result = BoxMetrics::default();
    let mut previous: Option<char> = None;
    let mut characters = text.chars().peekable();
    while let Some(raw) = characters.next() {
        let ch = if raw == '-' { '\u{2212}' } else { raw };
        let m = face.glyph(ch)?;
        let binary = matches!(ch, '+' | '\u{2212}') && previous.is_some();
        let punctuation = ch == '.'
            && !(previous.is_some_and(|ch| ch.is_ascii_digit())
                && characters.peek().is_some_and(|ch| ch.is_ascii_digit()));
        if binary {
            result.width += quad * 0.2;
        }
        glyphs.push(ScientificGlyph {
            face_index: 0,
            character: ch,
            glyph_id: m.glyph,
            font_size_pt: size,
            x: origin + result.width,
            y: 0.0,
        });
        result.width += m.advance;
        if binary || punctuation {
            result.width += quad * 0.2;
        }
        result.height = result.height.max(m.height);
        result.depth = result.depth.max(m.depth);
        previous = Some(raw);
    }
    Ok(result)
}
