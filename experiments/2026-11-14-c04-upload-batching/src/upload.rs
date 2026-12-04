//! Minimal equivalent reproduction of the product's frame upload protocol.
//!
//! Reproduced from `src-core/plotq-core/src/render/upload/mod.rs`
//! (sha256 `b68b9d6f03dadccc...`) and `budget.rs` (`f8c06422a8038100...`) at
//! product HEAD `e9d2784f78d92d60a2406503692b4b8808f653bb`.
//!
//! What is reproduced:
//! - one mapped staging slot, written once per frame, unmapped at submit;
//! - one `copy_buffer_to_buffer` per span (`mod.rs:516-525`);
//! - the `MIN_SLOT_BYTES`/`MAX_SLOT_BYTES`/`MAX_TOTAL_BYTES`/`MAX_SLOTS`
//!   pool budget and the `fallback_direct` path (`mod.rs:534-551`);
//! - `COPY_ALIGN = 4` offset and size alignment.
//!
//! Deliberate deviations, all recorded in `README.md`:
//! - the slot is not recycled through `map_buffer_on_submit`; the experiment
//!   maps and unmaps synchronously and waits outside the timed endpoints, so
//!   the pool never holds more than one submitted slot;
//! - `reissue`/`abort_frame`/`commit` token bookkeeping is reduced to an open
//!   flag plus a frame id, because the experiment drives one frame at a time;
//! - `Queue::write_buffer` fallback is issued exactly as the product does, but
//!   its driver-side staging is not modelled.
//!
//! The reproduction is *not* the product code path. Numbers from it explain
//! the shape of the cost (copies per frame, staged bytes, extra coverage); the
//! product A/B table in `reports/` stays the authority for end-to-end timing.

use std::time::{Duration, Instant};

use crate::input::Target;
use crate::resources::Resources;
use crate::span::Plan;

/// Smallest staging slot (`mod.rs:61`).
pub const MIN_SLOT_BYTES: u64 = 64 * 1024;
/// Largest single staging slot (`mod.rs:64`).
pub const MAX_SLOT_BYTES: u64 = 8 * 1024 * 1024;
/// Pool capacity budget (`mod.rs:66`).
pub const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
/// Slot record budget (`mod.rs:68`). One frame at a time never reaches it.
#[cfg(test)]
pub const MAX_SLOTS: usize = 8;

/// Timing endpoints for one arm on one frame. Each field is measured with its
/// own clock pair; they are never summed into a "GPU time".
#[derive(Debug, Default, Clone, Copy)]
pub struct Timings {
    /// Plan construction: segment resolution and range packing.
    pub plan: Duration,
    /// Staging fill, encoder creation and copy encoding.
    pub encode: Duration,
    /// `encoder.finish()` only.
    pub finish: Duration,
    /// `queue.submit` call only.
    pub submit: Duration,
    /// Blocking completion wait after submit. A host block, not GPU time.
    pub wait: Duration,
    /// Wall clock over the whole arm.
    pub total: Duration,
}

/// Per-frame counters. `copies` is observed, never derived.
#[derive(Debug, Default, Clone, Copy)]
pub struct Counters {
    pub copies: u64,
    pub staged_bytes: u64,
    pub requested_bytes: u64,
    pub effective_bytes: u64,
    pub fill_bytes: u64,
    pub empty_writes: u64,
    pub fallback: bool,
    pub slot_bytes: u64,
}

/// Run one plan through the reproduced protocol.
///
/// The staging buffer is created per call and dropped after the wait, which
/// keeps resource creation out of the per-frame comparison and makes the
/// staging cost visible as its own allocation. `slot_bytes` reports the
/// capacity the product's `acquire` would have chosen.
pub fn execute(resources: &Resources, plan: &Plan) -> Result<(Timings, Counters), String> {
    execute_timed(resources, plan, Duration::ZERO)
}

/// Same as `execute`, with the planner cost passed in so it is reported next to
/// the GPU-side endpoints instead of disappearing into the caller.
pub fn execute_timed(
    resources: &Resources,
    plan: &Plan,
    plan_time: Duration,
) -> Result<(Timings, Counters), String> {
    let mut counters = Counters {
        staged_bytes: plan.arena_bytes(),
        requested_bytes: plan.requested_bytes,
        effective_bytes: plan.effective_bytes,
        fill_bytes: plan.fill_bytes,
        empty_writes: plan.empty_writes,
        ..Default::default()
    };
    let total_start = Instant::now();

    if plan.spans.is_empty() {
        let timings = Timings {
            plan: plan_time,
            total: plan_time + total_start.elapsed(),
            ..Default::default()
        };
        return Ok((timings, counters));
    }

    let used = plan.arena.len() as u64;
    let slot_bytes = used
        .max(crate::span::COPY_ALIGN)
        .next_power_of_two()
        .clamp(MIN_SLOT_BYTES, MAX_SLOT_BYTES);
    counters.slot_bytes = slot_bytes;

    let encode_start = Instant::now();
    let fits = used <= MAX_SLOT_BYTES && slot_bytes <= MAX_TOTAL_BYTES;
    let mut encoder = resources
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("c04 upload encoder"),
        });
    let _staging = if fits {
        let buffer = resources.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("c04 upload staging"),
            size: slot_bytes,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        {
            let mut view = buffer
                .slice(..)
                .get_mapped_range_mut()
                .map_err(|error| format!("staging map failed: {error}"))?;
            view.slice(..plan.arena.len()).copy_from_slice(&plan.arena);
        }
        buffer.unmap();
        for span in &plan.spans {
            encoder.copy_buffer_to_buffer(
                &buffer,
                span.start,
                resources.target(span.target),
                span.offset,
                span.len,
            );
            counters.copies += 1;
        }
        Some(buffer)
    } else {
        counters.fallback = true;
        None
    };
    let encode = encode_start.elapsed();

    let finish_start = Instant::now();
    let encoded = if fits { Some(encoder.finish()) } else { None };
    let finish = finish_start.elapsed();

    let submit_start = Instant::now();
    let submission = if let Some(encoded) = encoded {
        Some(resources.queue.submit([encoded]))
    } else {
        for span in &plan.spans {
            let bytes = &plan.arena[span.start as usize..(span.start + span.len) as usize];
            resources
                .queue
                .write_buffer(resources.target(span.target), span.offset, bytes);
        }
        None
    };
    let submit = submit_start.elapsed();

    let wait_start = Instant::now();
    resources
        .device
        .poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: None,
        })
        .map_err(|error| format!("GPU wait failed: {error}"))?;
    let wait = wait_start.elapsed();

    Ok((
        Timings {
            plan: plan_time,
            encode,
            finish,
            submit,
            wait,
            total: plan_time + total_start.elapsed(),
        },
        counters,
    ))
}

/// Read one target buffer back to host memory. Always called outside the timed
/// endpoints; `correctness.rs` uses it for byte comparison.
pub fn read_back(resources: &Resources, target: Target) -> Result<Vec<u8>, String> {
    let size = resources.sizes[target.index()];
    let buffer = resources.target(target);
    let staging = resources.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("c04 readback staging"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = resources
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("c04 readback encoder"),
        });
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
    let submission = resources.queue.submit([encoder.finish()]);
    staging.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    resources
        .device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: None,
        })
        .map_err(|error| format!("readback wait failed: {error}"))?;
    let view = staging
        .slice(..)
        .get_mapped_range()
        .map_err(|error| format!("readback map failed: {error}"))?;
    let bytes = view.to_vec();
    drop(view);
    staging.unmap();
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{Layout, SceneSpec, UpdateMode, frame_writes};
    use crate::span::{plan_u0, plan_u2};

    #[test]
    fn slot_capacity_follows_the_product_budget() {
        assert_eq!(MIN_SLOT_BYTES, 64 * 1024);
        assert_eq!(MAX_SLOTS, 8);
        assert_eq!(MAX_TOTAL_BYTES, 16 * 1024 * 1024);
    }

    #[test]
    fn u0_and_u2_plan_the_same_requested_bytes() {
        let spec = SceneSpec {
            lines: 500,
            mode: UpdateMode::Dense,
            layout: Layout::Sequential,
            leases: crate::input::LeaseLayout::Contiguous,
        };
        let writes = frame_writes(&spec, 0);
        let u0 = plan_u0(&writes);
        let u2 = plan_u2(&writes, &[]);
        assert_eq!(u0.requested_bytes, u2.requested_bytes);
        assert_eq!(u0.empty_writes, u2.empty_writes);
    }

    #[test]
    fn u2_arena_bytes_split_into_effective_and_fill() {
        let spec = SceneSpec {
            lines: 500,
            mode: UpdateMode::Dense,
            layout: Layout::Sequential,
            leases: crate::input::LeaseLayout::Contiguous,
        };
        let writes = frame_writes(&spec, 0);
        let u2 = plan_u2(&writes, &[]);
        assert_eq!(u2.arena_bytes(), u2.effective_bytes + u2.fill_bytes);
        assert_eq!(u2.fill_bytes, 0, "no ownership declared, no fill");
    }
}
