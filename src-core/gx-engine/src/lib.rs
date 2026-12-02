//! Experimental, Python-independent chart engine.
//!
//! The initial API covers owned Line2D input, atomic per-line updates, the
//! f64 linear transform, finite-run segmentation and an experimental
//! linear-axis tick locator/formatter subset.
//!
//! The deleted CPU/lyon stroke tessellator has no product entry. The optional
//! `gpu` feature compiles [`render::line`]: GPU stroke expansion, dash generation,
//! curve flattening and direct render-target drawing, with CPU validation,
//! topology preparation and resident-resource management. Without it the crate stays
//! device-independent for model, solve and finite-run consumers. This crate
//! provides no Matplotlib API compatibility yet.

pub mod color;
pub mod draw;
pub mod geometry;
pub mod interaction;
pub mod model;
pub mod numeric;
#[cfg(feature = "gpu")]
pub mod render;
pub mod solve;
#[cfg(feature = "text")]
pub mod text;
