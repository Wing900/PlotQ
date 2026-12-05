//! Device-independent draw ordering, frame metadata and rectangular clip plans.
//!
//! These plans describe per-artist state. Render-pass wiring lives in the
//! `render` module; declaring the modules does not enable transparency.

pub mod clip;
pub mod frame;
pub mod order;
