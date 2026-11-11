//! Experimental, Python-independent chart engine.
//!
//! The initial API covers owned Line2D input, atomic per-line updates, the
//! f64 linear transform, finite-run segmentation and an experimental
//! linear-axis tick locator/formatter subset.
//!
//! The deleted CPU/lyon stroke tessellator has no product entry. The optional
//! `gpu` feature compiles the new [`render::line`] route: CPU preparation is
//! implemented, while GPU drawing and WGSL expansion are explicitly pending and
//! return a typed "not implemented" error. Without the feature the crate stays
//! device-independent for model, solve and finite-run consumers. This crate
//! provides no Matplotlib API compatibility yet.

pub mod geometry;
pub mod model;
#[cfg(feature = "gpu")]
pub mod render;
pub mod solve;
