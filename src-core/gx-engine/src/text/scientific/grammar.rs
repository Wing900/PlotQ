use super::ScientificError;

/// Borrowed semantic input for the exact frontend scientific-number grammar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScientificExpression<'a> {
    /// Leading numeric characters, including optional signs/decimal points.
    pub coefficient: &'a str,
    /// Digits/decimal points following an optional multiplication command.
    pub multiplied_base: Option<&'a str>,
    /// Characters in an optional trailing superscript group.
    pub exponent: Option<&'a str>,
}

impl<'a> ScientificExpression<'a> {
    /// Parse the existing `$\mathdefault{...}$` grammar without normalizing it.
    /// Repeated signs and punctuation are preserved as the official parser does.
    pub fn parse(text: &'a str) -> Result<Self, ScientificError> {
        let inner = text
            .strip_prefix(r"$\mathdefault{")
            .and_then(|text| text.strip_suffix("}$"))
            .ok_or(ScientificError::UnsupportedSyntax)?;
        let (body, exponent) = if let Some((body, exponent)) = inner.split_once("^{") {
            let exponent = exponent
                .strip_suffix('}')
                .ok_or(ScientificError::UnsupportedSyntax)?;
            if !number(exponent, true) {
                return Err(ScientificError::UnsupportedSyntax);
            }
            (body, Some(exponent))
        } else {
            (inner, None)
        };
        let (coefficient, multiplied_base) = if let Some((left, right)) = body.split_once(r"\times")
        {
            if !number(right, false) {
                return Err(ScientificError::UnsupportedSyntax);
            }
            (left, Some(right))
        } else {
            (body, None)
        };
        if !number(coefficient, true) {
            return Err(ScientificError::UnsupportedSyntax);
        }
        Ok(Self {
            coefficient,
            multiplied_base,
            exponent,
        })
    }
}

fn number(text: &str, signed: bool) -> bool {
    !text.is_empty()
        && text.chars().all(|ch| {
            ch.is_ascii_digit() || ch == '.' || signed && matches!(ch, '+' | '-' | '\u{2212}')
        })
}
