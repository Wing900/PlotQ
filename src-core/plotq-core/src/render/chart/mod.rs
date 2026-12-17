//! Figure and composition descriptions shared by native render targets.
//! Backends own command encoding, render targets and queue submission.

pub mod composition;

#[cfg(feature = "gpu")]
pub mod figure;
