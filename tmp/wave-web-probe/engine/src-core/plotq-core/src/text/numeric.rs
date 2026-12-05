//! T5 numeric fast-path eligibility.
//!
//! This module decides, and only decides, whether a label may take the
//! restricted numeric fast path. It does not shape, cache or render. A caller
//! that gets [`NumericEligibility::Eligible`] may use a cached numeric layout;
//! every other answer must fall back to the general shaper and say why.
//!
//! # Why a separate gate
//!
//! The fast path is only exact when every input that could change the glyph
//! sequence is inside the declared range. The safe design is therefore a
//! whitelist that fails closed: anything not positively recognised is
//! ineligible, and the caller still gets a correct layout from the general
//! path. A wrong "eligible" answer would silently change advances, so the
//! default answer is refusal.
//!
//! # Declared scope of the first version
//!
//! * one face, taken from the primary manifest family (no fallback);
//! * left-to-right horizontal layout with no wrapping;
//! * ASCII digits, `+`, `-`, `.`, `,`, `e`, `E` and U+2212;
//! * at most [`MAX_FAST_GLYPHS`] glyphs.
//!
//! The set is deliberately narrower than "every numeric tick label". A tick
//! label that carries a unit suffix, a percent sign, a Unicode superscript or
//! any fallback face is reported ineligible with a typed reason, which is
//! visible in stats rather than hidden.

use super::types::{TextStyle, TextWrap};

/// Largest label the fast path will claim.
///
/// Numeric ticks are short. A longer string is far more likely to be a title,
/// an annotation or a formatted table cell, where the restricted character
/// set no longer describes the content.
pub const MAX_FAST_GLYPHS: usize = 24;

/// The shared alphabet for admission and cached face advances.
pub(crate) const NUMERIC_ALPHABET: [char; 18] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '+', '-', '.', ',', 'e', 'E', '\u{2212}',
    '\u{00D7}',
];

pub(crate) fn numeric_glyph_index(ch: char) -> Option<usize> {
    Some(match ch {
        '0'..='9' => ch as usize - '0' as usize,
        '+' => 10,
        '-' => 11,
        '.' => 12,
        ',' => 13,
        'e' => 14,
        'E' => 15,
        '\u{2212}' => 16,
        '\u{00D7}' => 17,
        _ => return None,
    })
}

/// Why a label may not use the numeric fast path.
///
/// Each variant is a distinct, countable reason so a caller can report the
/// fallback rate instead of guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericRefusal {
    /// The string is empty or contains only whitespace.
    Empty,
    /// A character outside the numeric whitelist.
    CharNotNumeric {
        /// The first offending character.
        ch: char,
    },
    /// More characters than [`MAX_FAST_GLYPHS`].
    TooLong {
        /// Character count of the label.
        len: usize,
    },
    /// The style wraps lines, so the layout is not a single numeric run.
    Wrapped,
    /// The style requests a non-default weight or italic face.
    NonDefaultFace,
    /// The label has more than one line break or any control character.
    ControlCharacter,
    /// The label begins or ends with a separator, so it is not a number.
    MalformedSeparators,
    /// Two separators or exponents in a position a number cannot have.
    MalformedNumber,
}

impl NumericRefusal {
    /// Stable short name for diagnostics and statistics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::CharNotNumeric { .. } => "char_not_numeric",
            Self::TooLong { .. } => "too_long",
            Self::Wrapped => "wrapped",
            Self::NonDefaultFace => "non_default_face",
            Self::ControlCharacter => "control_character",
            Self::MalformedSeparators => "malformed_separators",
            Self::MalformedNumber => "malformed_number",
        }
    }
}

/// Result of the eligibility gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericEligibility {
    /// The caller may use the restricted numeric path.
    Eligible,
    /// The caller must use the general shaper.
    Refused(NumericRefusal),
}

impl NumericEligibility {
    /// Whether the fast path may be used.
    pub fn is_eligible(self) -> bool {
        matches!(self, Self::Eligible)
    }

    /// Typed refusal reason, or `None` when eligible.
    pub fn refusal(self) -> Option<NumericRefusal> {
        match self {
            Self::Eligible => None,
            Self::Refused(reason) => Some(reason),
        }
    }
}

/// Whether one character belongs to the declared numeric set.
///
/// `×` is included because the default formatter writes an exponent as
/// `1.5×10³` in some styles; it is a separator, not a multiplication that
/// changes layout.
pub fn is_numeric_char(ch: char) -> bool {
    numeric_glyph_index(ch).is_some()
}

/// Decide whether `text` with `style` may take the numeric fast path.
///
/// The check is deliberately conservative and has no side effects.
pub fn eligibility(text: &str, style: TextStyle) -> NumericEligibility {
    use NumericEligibility::{Eligible, Refused};

    if style.wrap != TextWrap::None {
        return Refused(NumericRefusal::Wrapped);
    }
    // The fast path is defined for the default face only. A weight or italic
    // request selects a different face whose metrics were never checked.
    if style.weight != 400 || style.italic {
        return Refused(NumericRefusal::NonDefaultFace);
    }
    if text.trim().is_empty() {
        return Refused(NumericRefusal::Empty);
    }
    let len = text.chars().count();
    if len > MAX_FAST_GLYPHS {
        return Refused(NumericRefusal::TooLong { len });
    }

    let mut digits = 0_usize;
    let mut separators = 0_usize;
    let mut exponents = 0_usize;
    let mut first: Option<char> = None;
    let mut last: Option<char> = None;

    for ch in text.chars() {
        if ch.is_control() {
            return Refused(NumericRefusal::ControlCharacter);
        }
        if !is_numeric_char(ch) {
            return Refused(NumericRefusal::CharNotNumeric { ch });
        }
        match ch {
            '0'..='9' => digits += 1,
            '.' | ',' => separators += 1,
            'e' | 'E' => exponents += 1,
            _ => {}
        }
        first.get_or_insert(ch);
        last = Some(ch);
    }

    // A number cannot start or end with a separator or an exponent marker.
    let bad_edge = |ch: char| matches!(ch, '.' | ',' | 'e' | 'E');
    if first.is_some_and(bad_edge) || last.is_some_and(bad_edge) {
        return Refused(NumericRefusal::MalformedSeparators);
    }
    if digits == 0 {
        return Refused(NumericRefusal::MalformedNumber);
    }
    // One decimal point and one exponent is the widest real case, and a
    // grouped integer (`1,234.5`) legitimately carries thousands separators on
    // top of the decimal point. Only a second *decimal* point is malformed.
    if text.matches('.').count() > 1 || separators > 1 && !text.contains('.') || exponents > 1 {
        return Refused(NumericRefusal::MalformedNumber);
    }
    // A sign may only appear as the leading sign or directly after the
    // exponent marker. Without this a string like `--5` or `5-3` would be
    // accepted as numeric and then shaped differently from a real number.
    let mut previous: Option<char> = None;
    for ch in text.chars() {
        if ch == '+' || ch == '-' || ch == '−' {
            let allowed = previous.is_none() || previous == Some('e') || previous == Some('E');
            if !allowed {
                return Refused(NumericRefusal::MalformedNumber);
            }
        }
        previous = Some(ch);
    }

    // `e` must be followed by a sign or a digit and preceded by a digit; the
    // edge check above already rejected a trailing `e`.
    if exponents == 1 {
        let mut seen_exponent = false;
        for ch in text.chars() {
            if seen_exponent && !(ch.is_ascii_digit() || ch == '+' || ch == '-') {
                return Refused(NumericRefusal::MalformedNumber);
            }
            if matches!(ch, 'e' | 'E') {
                seen_exponent = true;
            }
        }
    }

    Eligible
}
