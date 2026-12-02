//! Explicit locale and math presentation of native numeric label products.
use super::{AxisError, ScalarFormatter};

/// Locale declarations read at the API boundary; no process-global locale here.
#[derive(Clone, Debug)]
pub struct NumericLocale<'a> {
    /// Decimal separator.
    pub decimal_point: &'a str,
    /// Separator between integer groups.
    pub thousands_sep: &'a str,
    /// Group sizes from right to left: zero repeats, 127 terminates.
    pub grouping: &'a [u8],
}
/// Numeric syntax options, supplied separately from magnitude selection.
#[derive(Clone, Debug, Default)]
pub struct NumberPresentation<'a> {
    /// Enables MathText wrappers and comma escaping for locale substitutions.
    pub math_text: bool,
    /// Enables TeX wrappers without MathText's locale comma escaping.
    pub use_tex: bool,
    /// Optional locale formatting declarations.
    pub locale: Option<NumericLocale<'a>>,
}
impl NumberPresentation<'_> {
    pub(super) fn number(&self, text: &str) -> String {
        let Some(locale) = &self.locale else {
            return text.to_owned();
        };
        let (integer, fraction) = text
            .split_once('.')
            .map_or((text, None), |(a, b)| (a, Some(b)));
        let ascii = integer.replace('−', "-");
        let mut remaining = ascii.as_str();
        let mut groups = Vec::new();
        let mut left = "";
        let mut index = 0;
        let mut previous = 0;
        loop {
            let declared = locale.grouping.get(index).copied().unwrap_or(127);
            let size = if declared == 0 {
                previous
            } else {
                usize::from(declared)
            };
            if size == 0 || declared == 127 {
                break;
            }
            if remaining.is_empty() || !remaining.as_bytes().last().is_some_and(u8::is_ascii_digit)
            {
                left = remaining;
                remaining = "";
                break;
            }
            let split = remaining.len().saturating_sub(size);
            groups.push(&remaining[split..]);
            remaining = &remaining[..split];
            if declared != 0 {
                previous = size;
                index += 1;
            }
        }
        if !remaining.is_empty() {
            groups.push(remaining);
        }
        groups.reverse();
        let mut result = format!("{left}{}", groups.join(locale.thousands_sep));
        if integer.contains('−') {
            result = result.replace('-', "−");
        }
        if let Some(fraction) = fraction {
            result.push_str(locale.decimal_point);
            result.push_str(fraction);
        }
        if self.math_text {
            result = result.replace(',', "{,}");
        }
        result
    }
    /// Format-string metadata published to the standard formatter instance.
    pub fn format_string(&self, decimals: usize) -> String {
        let fmt = format!("%1.{decimals}f");
        if self.math_text || self.use_tex {
            format!("$\\mathdefault{{{fmt}}}$")
        } else {
            fmt
        }
    }
    pub(super) fn label(&self, text: &str) -> String {
        let text = self.number(text);
        if self.math_text || self.use_tex {
            format!("$\\mathdefault{{{text}}}$")
        } else {
            text
        }
    }
}

impl ScalarFormatter {
    /// Render a tick from the formatter's published scale and format string.
    /// Selection of offset, exponent and precision remains a separate operation.
    pub fn present_tick(
        &self,
        value: f64,
        offset: f64,
        order: i32,
        template: &str,
        presentation: &NumberPresentation<'_>,
    ) -> Result<String, super::TemplateError> {
        let scaled = (value - offset) / 10.0_f64.powf(f64::from(order));
        let scaled = if scaled.abs() < 1e-8 { 0.0 } else { scaled };
        let (format, wrapped) = template
            .strip_prefix("$\\mathdefault{")
            .and_then(|s| s.strip_suffix("}$"))
            .map_or((template, false), |s| (s, true));
        let number = super::percent_template(format, scaled, "", None)?;
        let number = presentation.number(&number);
        let text = if wrapped {
            format!("$\\mathdefault{{{number}}}$")
        } else {
            number
        };
        Ok(if self.unicode_minus {
            text.replace('-', "−")
        } else {
            text
        })
    }

    /// Render axis-edge metadata from already-published numeric state.
    pub fn present_offset(
        &self,
        offset: f64,
        order: i32,
        presentation: &NumberPresentation<'_>,
    ) -> Result<String, AxisError> {
        if offset == 0.0 && order == 0 {
            return Ok(String::new());
        }
        let mut addition = if offset == 0.0 {
            String::new()
        } else {
            self.present_data(offset, presentation)?
        };
        if offset > 0.0 {
            addition.insert(0, '+');
        }
        let result = if presentation.math_text || presentation.use_tex {
            let magnitude = if order == 0 {
                String::new()
            } else {
                format!(
                    "\\times\\mathdefault{{{}}}",
                    self.present_data(super::power_of_ten(order)?, presentation)?
                )
            };
            format!("${magnitude}\\mathdefault{{{addition}}}$")
        } else {
            let magnitude = if order == 0 {
                String::new()
            } else {
                format!("1e{order}")
            };
            format!("{magnitude}{addition}")
        };
        Ok(self.fix_minus(result))
    }
    /// Render a finite nonzero value as scalar offset notation.
    pub fn present_data(
        &self,
        value: f64,
        presentation: &NumberPresentation<'_>,
    ) -> Result<String, AxisError> {
        let raw = self.format_data(value)?;
        let (significand, exponent) = raw
            .split_once('e')
            .map_or((raw.as_str(), None), |(a, b)| (a, Some(b)));
        let significand = presentation.number(significand);
        let Some(exponent) = exponent else {
            return Ok(significand);
        };
        let exponent = presentation.number(exponent);
        if presentation.math_text || presentation.use_tex {
            let power = format!("10^{{{exponent}}}");
            Ok(if significand == "1" {
                power
            } else {
                format!("{significand} \\times {power}")
            })
        } else {
            Ok(format!("{significand}e{exponent}"))
        }
    }
}
