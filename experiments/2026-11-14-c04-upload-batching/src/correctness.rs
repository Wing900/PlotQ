//! Correctness checks for the upload experiment.
//!
//! Two layers:
//! - **Host simulation** (`compare_plans`): apply both plans to identical prior
//!   buffers and compare the final images. This is the cheap check that runs in
//!   unit tests and needs no device.
//! - **Device readback** (`compare_on_device`): run both arms against real
//!   buffers, read back outside the timed endpoints, and compare. This is the
//!   authoritative check because it also catches a mis-encoded copy.
//!
//! The invariant under test: the final bytes of every target buffer must match
//! the product's last-write-wins semantics, whatever the copy granularity.

use crate::input::Target;
use crate::report::CorrectnessReport;
use crate::resources::Resources;
use crate::span::{Plan, simulate};
use crate::upload;

/// Compare two plans by simulating them onto the same non-zero prior frame.
///
/// A zeroed start would hide a hole that is silently zero-filled, so the
/// starting buffers carry seeded content of the full target size.
pub fn compare_plans(
    scene: &str,
    u0: &Plan,
    u2: &Plan,
    initial: &[Vec<u8>; 4],
) -> Vec<CorrectnessReport> {
    let left = simulate(u0, initial);
    let right = simulate(u2, initial);
    Target::ALL
        .iter()
        .map(|target| {
            let (a, b) = (&left[target.index()], &right[target.index()]);
            let compared = a.len().max(b.len()) as u64;
            let mut differing = 0u64;
            let mut first = None;
            for index in 0..compared as usize {
                let av = a.get(index).copied().unwrap_or(0);
                let bv = b.get(index).copied().unwrap_or(0);
                if av != bv {
                    differing += 1;
                    first.get_or_insert(index as u64);
                }
            }
            CorrectnessReport {
                scene: scene.to_string(),
                target: target.label().to_string(),
                u0_vs_u2_equal: differing == 0,
                differing_bytes: differing,
                compared_bytes: compared,
                first_difference: first,
            }
        })
        .collect()
}

/// Run both arms on the device and compare readback bytes.
///
/// Both arms start from the same non-zero prior contents. Draining alone does
/// not restore bytes written by the other arm. Initialization and readback stay
/// outside timed endpoints.
pub fn compare_on_device(
    scene: &str,
    resources: &Resources,
    u0: &Plan,
    u2: &Plan,
) -> Result<Vec<CorrectnessReport>, String> {
    let mut out = Vec::new();
    let initial = crate::span::prior_frame(resources.sizes);
    for target in Target::ALL {
        restore_prior(resources, &initial);
        upload::execute(resources, u0)?;
        resources.drain();
        let left = upload::read_back(resources, target)?;

        restore_prior(resources, &initial);
        upload::execute(resources, u2)?;
        resources.drain();
        let right = upload::read_back(resources, target)?;

        let compared = left.len().max(right.len()) as u64;
        let mut differing = 0u64;
        let mut first = None;
        for index in 0..compared as usize {
            let av = left.get(index).copied().unwrap_or(0);
            let bv = right.get(index).copied().unwrap_or(0);
            if av != bv {
                differing += 1;
                first.get_or_insert(index as u64);
            }
        }
        out.push(CorrectnessReport {
            scene: scene.to_string(),
            target: target.label().to_string(),
            u0_vs_u2_equal: differing == 0,
            differing_bytes: differing,
            compared_bytes: compared,
            first_difference: first,
        });
    }
    Ok(out)
}

fn restore_prior(resources: &Resources, initial: &[Vec<u8>; 4]) {
    for target in Target::ALL {
        resources
            .queue
            .write_buffer(resources.target(target), 0, &initial[target.index()]);
    }
    resources.queue.submit([]);
    resources.drain();
}

#[cfg(test)]
#[path = "correctness_tests.rs"]
mod tests;
