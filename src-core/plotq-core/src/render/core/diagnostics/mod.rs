//! Render diagnostics: resource counters, completion waits and frame reports.
//!
//! Device-neutral pieces live here: the process-wide resource counters
//! ([`counters`]) and the explicit completion-wait helpers ([`completion`])
//! that readback and diagnostics tools call. The GPU timestamp probe and the
//! wall-clock wait experiments stay outside `core` with the offscreen backend
//! that owns the device they measure; they cannot live under a layer that
//! must stay backend-independent.

pub mod completion;
pub mod counters;
pub mod transfer3d;
#[cfg(feature = "gpu")]
pub(crate) mod validation;
