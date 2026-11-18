//! Shared plumbing for the native-primitives validation driver.
//!
//! The driver only calls the product's public API. It owns input generation,
//! stage timing, submission, explicit readback and resource accounting. It
//! never reimplements a product algorithm and never writes into `src-core`.

pub mod correctness;
pub mod gx;
pub mod json;
pub mod lifecycle;
pub mod lock;
pub mod performance;
pub mod perf_replay;
pub mod png;
pub mod scenes;
pub mod stats;

use std::time::Instant;

/// Canvas the task book fixes for every scene: 800x600 at 100 DPI.
pub const WIDTH: u32 = 800;
/// Canvas height in physical pixels.
pub const HEIGHT: u32 = 600;
/// DPI the marker size and the Agg figure share.
pub const DPI: f64 = 100.0;

/// Wall-clock helper that reports nanoseconds since a start instant.
pub fn ns_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}
