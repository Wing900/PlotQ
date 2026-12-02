//! CPython numeric mini-language grouping over explicitly declared locale data.
use super::{NumericLocale, TemplateError, TemplateErrorKind};

impl NumericLocale<'_> {
    fn separators(&self, digits: usize) -> usize {
        let mut remaining = digits;
        let mut count = 0;
        let mut previous = 0;
        for &size in self.grouping {
            match size {
                127 => break,
                0 => {
                    if previous > 0 && remaining > 0 {
                        count += (remaining - 1) / previous;
                    }
                    break;
                }
                size => {
                    previous = usize::from(size);
                    if remaining <= previous {
                        break;
                    }
                    remaining -= previous;
                    count += 1;
                }
            }
        }
        count
    }

    /// Localize an unsigned ASCII mantissa, retaining its unlocalized exponent.
    /// Zero fill belongs inside the grouping operation; ordinary alignment is
    /// applied by the caller after this product has been formed.
    pub(super) fn numeric_body(&self, body: &str, width: usize) -> Result<String, TemplateError> {
        let (mantissa, exponent) = body
            .find(['e', 'E'])
            .map_or((body, ""), |i| body.split_at(i));
        let (integer, fraction) = mantissa
            .split_once('.')
            .map_or((mantissa, None), |(a, b)| (a, Some(b)));
        if !integer.bytes().all(|c| c.is_ascii_digit()) {
            return Ok(body.to_owned());
        }
        let suffix = exponent.chars().count()
            + fraction.map_or(0, |s| self.decimal_point.chars().count() + s.len());
        let separator_width = self.thousands_sep.chars().count();
        let length = |zeros: usize| {
            let digits = integer.len().saturating_add(zeros);
            digits
                .saturating_add(self.separators(digits).saturating_mul(separator_width))
                .saturating_add(suffix)
        };
        let mut low = 0;
        let mut high = width.saturating_sub(integer.len() + suffix);
        while low < high {
            let middle = low + (high - low) / 2;
            if length(middle) < width {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let mut digits = String::new();
        digits
            .try_reserve(low.checked_add(integer.len()).ok_or_else(memory)?)
            .map_err(|_| memory())?;
        digits.extend(std::iter::repeat_n('0', low));
        digits.push_str(integer);
        let mut groups = Vec::new();
        let mut end = digits.len();
        let mut index = 0;
        let mut previous = 0;
        loop {
            let declared = self.grouping.get(index).copied().unwrap_or(127);
            let size = if declared == 0 {
                previous
            } else {
                usize::from(declared)
            };
            if declared == 127 || size == 0 || end <= size {
                break;
            }
            let start = end - size;
            groups.push(&digits[start..end]);
            end = start;
            if declared != 0 {
                previous = size;
                index += 1;
            }
        }
        groups.push(&digits[..end]);
        groups.reverse();
        let mut result = groups.join(self.thousands_sep);
        if let Some(fraction) = fraction {
            result.push_str(self.decimal_point);
            result.push_str(fraction);
        }
        result.push_str(exponent);
        Ok(result)
    }
}

fn memory() -> TemplateError {
    TemplateError::new(
        TemplateErrorKind::Memory,
        "numeric locale padding allocation failed",
    )
}
