//! Resource-lifecycle acceptance adapter.
//!
//! This module is deliberately self-contained: it depends only on `serde` and
//! `serde_json`, never on the acceptance crate's own types. That lets the
//! integration owner drop it at `tools/gx-acceptance/src/resources/` and wire a
//! thin call site, and lets the standalone experiment crate in
//! `experiments/2026-11-12-c03-resources/` compile the exact same source before
//! the wiring exists.
//!
//! Division of labour:
//!
//! * the probe (`experiments/2026-11-12-c03-resources/`) drives the renderer and
//!   writes a raw result; it asserts nothing the gate cannot re-derive;
//! * this module re-derives every lifecycle invariant from the recorded
//!   counters and applies the frozen budget, if any.
//!
//! A missing result is `NotRun`. A result whose identity does not match the
//! current source or standard is `NotRun` (stale). A broken invariant, a
//! malformed file or a failed budget is `Fail`. A complete, healthy run with a
//! pending budget is `ReviewRequired`; the measured numbers are always printed
//! so they can be used to calibrate that budget.

mod assess;
mod spec;
pub mod types;

pub use assess::assess;
pub use spec::validate_spec;
pub use types::{Envelope, FrozenProbe, PHASES, ProbeResult, ProbeSpec, ResourceBudget, Verdict};

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests;
