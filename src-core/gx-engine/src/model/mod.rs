//! Authoritative committed input, with explicit ownership and revision boundaries.

mod error;
mod line;

pub use error::ModelError;
pub use line::{Line2D, LineData, LineId, LineRevisions, LineStyle, LineUpdate, Point2, Revision};
