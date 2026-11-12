//! Device-independent draw ordering and rectangular clip plans.
//!
//! These plans describe per-artist state. Render-pass wiring is a separate C04
//! integration task; declaring the modules does not enable transparency.

pub mod clip;
pub mod order;
