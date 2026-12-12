//! Resource-lifecycle acceptance adapter.
//!
//! This module is deliberately self-contained: it depends only on `serde` and
//! `serde_json`, never on the acceptance crate's own types. The CLI and standalone resource driver share this source.
//!
//! Division of labour:
//!
//! * the probe (`acceptance/resources/`) drives the renderer and
//!   writes a raw result with production-time provenance; it asserts nothing the
//!   gate cannot re-derive;
//! * this module re-derives every lifecycle invariant from the recorded
//!   counters and applies the frozen budget, if any.
//!
//! A missing result is `NotRun`. A result whose identity does not match the
//! current source, standard or lockfile is `NotRun` (stale). A broken invariant,
//! a malformed file, an envelope that disagrees with the result's own
//! provenance, or a failed budget is `Fail`. A complete, healthy run with a
//! pending budget is `ReviewRequired`; the measured numbers are always printed
//! so they can be used to calibrate that budget.

mod assess;
mod scenarios;
mod spec;
pub mod types;

pub use assess::assess;
pub use spec::validate_spec;
pub use types::{
    Envelope, FrozenProbe, PHASES, ProbeResult, ProbeSpec, REQUIRED_SCENARIOS, ResourceBudget,
    ScenarioRecord, ScenarioStep, SpecDash, SpecLine, SpecPath, Verdict,
};

/// Workspace-relative standalone probe manifest. The command and its arguments
/// are fixed in the tool; a standard only selects data and evidence paths.
#[allow(dead_code)]
pub const PROBE_MANIFEST: &str = "acceptance/resources/Cargo.toml";
/// Workspace-relative standalone probe lockfile.
#[allow(dead_code)]
pub const PROBE_LOCK: &str = "acceptance/resources/Cargo.lock";
/// Cargo binary target name of the standalone probe.
#[allow(dead_code)]
pub const PROBE_BINARY_NAME: &str = "gx-c03-resources";
/// Only specs below this workspace-relative prefix may be selected.
#[allow(dead_code)]
pub const PROBE_SPEC_PREFIX: &str = "tests/fixtures/resources/";

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests;
