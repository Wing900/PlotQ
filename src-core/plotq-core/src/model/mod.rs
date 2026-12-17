//! Authoritative committed input, with explicit ownership and revision boundaries.

mod error;
mod line;
mod path;

pub use error::ModelError;
#[cfg(feature = "gpu")]
pub(crate) use line::SampleAxis;
pub use line::{Line2D, LineData, LineId, LineRevisions, LineStyle, LineUpdate, Point2, Revision};
pub use path::{Path2D, PathCommand, PathData, PathError, PathId, PathRevisions, PathUpdate};

mod point_refs;
pub use point_refs::{PointRef, PointRefError, PointRefKind, PointRefs};
#[cfg(test)]
mod point_refs_tests;
