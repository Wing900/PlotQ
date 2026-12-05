//! Monotonic clock for render measurements on native and browser targets.
pub(crate) use std::time::Duration;
#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
pub(crate) use std::time::Instant;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) use web_time::Instant;
