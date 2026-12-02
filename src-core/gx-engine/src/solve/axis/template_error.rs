//! Language-level template failures, independent of Python exception objects.
use super::AxisError;

/// Observable numeric template failure category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateErrorKind {
    /// Invalid specification or syntax.
    Value,
    /// Missing keyword field.
    Key,
    /// Missing positional field.
    Index,
    /// Missing scalar attribute.
    Attribute,
    /// Invalid operand type or argument count.
    Type,
    /// Integer conversion outside the permitted domain.
    Overflow,
    /// Failed checked allocation.
    Memory,
}

/// Owned diagnostic returned before any formatted result is published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError {
    /// Exception category for an API adapter to translate.
    pub kind: TemplateErrorKind,
    /// Diagnostic payload; Key carries the missing key itself.
    pub message: String,
}
impl TemplateError {
    pub(super) fn new(kind: TemplateErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}
impl From<AxisError> for TemplateError {
    fn from(error: AxisError) -> Self {
        Self::new(TemplateErrorKind::Memory, error.to_string())
    }
}
impl std::fmt::Display for TemplateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for TemplateError {}
