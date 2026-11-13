//! Structural and identity validation. These checks run before any numeric
//! comparison so that a malformed or provenance-incomplete pair never reaches
//! a MATCH verdict.
//!
//! Gates are split by responsibility: neutral input, file identity, output
//! shape and cross-file agreement. Comparison tolerances live in `compare.rs`;
//! this module uses only the structural sanity bound.

mod cross;
mod identity;
mod input;
mod output;

use crate::model::{Issue, Severity};

pub(crate) use cross::cross_check;
pub(crate) use identity::{validate_candidate, validate_oracle};
pub(crate) use input::validate_scene_file;

pub(crate) fn errors_only(issues: &[Issue]) -> bool {
    issues.iter().any(|issue| issue.severity == Severity::Error)
}
