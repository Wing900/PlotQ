//! Immutable text-layout products reuse the existing per-line shape handles.
use super::{LineLayout, LineLayoutError};
use crate::text::{ShapedText, TextError};
use std::sync::Arc;

/// Geometry plus the resident plain line shapes consumed by a drawing owner.
#[derive(Debug, Clone)]
pub struct PlainTextLayout {
    /// Composed multiline, alignment and rotation geometry.
    pub geometry: LineLayout,
    /// Existing shape-cache handles; empty lines carry no shape.
    pub shapes: Vec<Option<Arc<ShapedText>>>,
}

/// Failure from the shared text owner or the pure box solver.
#[derive(Debug, Clone, PartialEq)]
pub enum PlainLayoutError {
    /// Font or shaping failure.
    Text(TextError),
    /// Invalid or unallocatable geometry.
    Layout(LineLayoutError),
}
impl std::fmt::Display for PlainLayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(e) => e.fmt(f),
            Self::Layout(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for PlainLayoutError {}
impl From<TextError> for PlainLayoutError {
    fn from(e: TextError) -> Self {
        Self::Text(e)
    }
}
impl From<LineLayoutError> for PlainLayoutError {
    fn from(e: LineLayoutError) -> Self {
        Self::Layout(e)
    }
}
