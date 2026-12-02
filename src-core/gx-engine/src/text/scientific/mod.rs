//! Restricted scientific MathText syntax and device-independent box layout.
//!
//! Only the frontend numeric grammar is accepted. No arbitrary TeX parser,
//! Python fallback, second font database or independent layout cache exists.
//! Metric policy is explicit so native font-set declarations can preserve
//! math-font-family behavior independently of the actual regular glyph face.

pub(crate) mod boxes;
pub(crate) mod composition;
mod numeric_extended;
pub(crate) mod syntax;
pub(crate) use numeric_extended::layout as layout_extended_default;
mod family;
mod grammar;
mod layout;
pub(crate) mod metrics;

use super::TextError;
pub use family::ScientificFamily;
pub use grammar::ScientificExpression;
pub use layout::{ScientificGlyph, ScientificLayout, ScientificMetric, ScientificParameters};

/// Explicit failure of the restricted scientific notation route.
#[derive(Debug, Clone, PartialEq)]
pub enum ScientificError {
    /// Syntax lies outside the frontend's frozen numeric grammar.
    UnsupportedSyntax,
    /// The declared regular face/style cannot provide exact numeric metrics.
    UnsupportedFont,
    /// Invalid numeric layout parameters or unrepresentable font sizing.
    NumericLimit,
    /// A requested output allocation failed.
    Allocation,
    /// A shared text-service operation failed.
    Text(TextError),
}

impl std::fmt::Display for ScientificError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSyntax => write!(f, "unsupported scientific numeric syntax"),
            Self::UnsupportedFont => write!(
                f,
                "scientific layout requires the declared regular numeric font"
            ),
            Self::NumericLimit => write!(f, "scientific layout numeric limit"),
            Self::Allocation => write!(f, "scientific layout allocation failed"),
            Self::Text(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for ScientificError {}

pub(crate) use layout::layout;
pub(crate) use metrics::NumericFace;

#[cfg(test)]
mod fallback_tests;
#[cfg(test)]
mod family_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod extended_tests;

pub(crate) mod font_bindings;
pub(crate) mod font_selection;
pub use font_bindings::ScientificFontBindings;
