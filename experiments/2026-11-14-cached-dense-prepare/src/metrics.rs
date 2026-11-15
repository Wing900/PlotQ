//! Per-frame timing, counters and the prepare-stage split.
//!
//! The endpoint is `total_ns`: from the first model commit of a frame to the
//! end of the wait for that frame's submission. Input generation, warmup,
//! tracing, PNG writes and pixel readback stay outside the measured region.
//!
//! `prepare_ns` is the product prepare call. `PrepareSplit` divides that same
//! call into the stages the product already runs, so the split can be read
//! against the total without moving a boundary.

use serde::Serialize;

/// Nanoseconds spent in each frame stage.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameTiming {
    /// Model commits for this frame.
    pub update_ns: u64,
    /// The product prepare call: validation, geometry, resource updates and
    /// upload recording.
    pub prepare_ns: u64,
    /// Encoder creation, pass encoding and `finish`.
    pub encode_ns: u64,
    /// The `Queue::submit` call alone.
    pub submit_ns: u64,
    /// CPU block until this submission completes.
    pub wait_ns: u64,
    /// Whole frame, update start to wait end. The primary endpoint.
    pub total_ns: u64,
}

/// Observation-only split of the prepare call.
///
/// Every field is measured inside the same prepare call `prepare_ns` covers,
/// so the fields are disjoint and their sum is `prepare_ns`.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct PrepareSplit {
    /// Frame metadata validation, slot planning and request preflight.
    pub validate_ns: u64,
    /// Arena reserve pre-pass.
    pub reserve_ns: u64,
    /// Per-request geometry: prepare cache, O(N) scan, f32 encode, packing.
    pub geometry_ns: u64,
    /// The part of `geometry` inside `LinePreparer::prepare`: revision check,
    /// O(N) scan and f32 encoding.
    pub geometry_scan_ns: u64,
    /// The part of `geometry` inside `LineResources::update_geometry`: resource
    /// plan, uniform key, lease, shadow write and legacy payload.
    pub geometry_bookkeeping_ns: u64,

    /// Instanced decision, descriptor build and residency invalidation.
    pub instances_ns: u64,
    /// Per-artist uniform and run-id writes a batch did not replace.
    pub legacy_ns: u64,
    /// Descriptor upload and merged point span emission.
    pub upload_ns: u64,
    /// Byte accounting and plan finalization.
    pub finish_ns: u64,
}

/// Per-frame resource and work counters.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameCounters {
    /// Draw calls encoded.
    pub draws: u64,
    /// `copy_buffer_to_buffer` commands the frame's upload flush encoded.
    pub copies: u64,
    /// Upload writes the frame recorded.
    pub writes: u64,
    /// Point bytes the frame asked the arena to change.
    pub point_upload_bytes: u64,
    /// Run-id bytes the frame wrote.
    pub run_id_upload_bytes: u64,
    /// Uniform bytes the frame wrote.
    pub uniform_upload_bytes: u64,
    /// Descriptor bytes the frame wrote.
    pub descriptor_upload_bytes: u64,
    /// Point spans emitted by merged point uploads.
    pub merged_point_spans: u64,
    /// Slots drawn through an instanced batch.
    pub instanced_slots: u64,
    /// Slots drawn through the per-artist encoder.
    pub legacy_slots: u64,
    /// Buffers created this frame.
    pub buffer_creations: u64,
    /// Arena point capacity in points after this frame.
    pub arena_point_capacity: u64,
    /// Arena growths so far.
    pub arena_growths: u64,
    /// Lines whose coordinates this frame replaced.
    pub data_changed: u64,
    /// Lines whose style this frame replaced.
    pub style_changed: u64,
    /// Index lookups the resident-line store answered during this frame.
    pub line_lookups: u64,
    /// Heap allocations the draw made, observed by the counting allocator.
    pub frame_allocations: u64,
    /// Bytes those allocations requested.
    pub frame_allocated_bytes: u64,
}

impl FrameCounters {
    /// Sum two counter sets, for whole-run totals.
    pub fn add(self, other: Self) -> Self {
        Self {
            draws: self.draws + other.draws,
            copies: self.copies + other.copies,
            writes: self.writes + other.writes,
            point_upload_bytes: self.point_upload_bytes + other.point_upload_bytes,
            run_id_upload_bytes: self.run_id_upload_bytes + other.run_id_upload_bytes,
            uniform_upload_bytes: self.uniform_upload_bytes + other.uniform_upload_bytes,
            descriptor_upload_bytes: self.descriptor_upload_bytes + other.descriptor_upload_bytes,
            merged_point_spans: self.merged_point_spans + other.merged_point_spans,
            instanced_slots: self.instanced_slots + other.instanced_slots,
            legacy_slots: self.legacy_slots + other.legacy_slots,
            buffer_creations: self.buffer_creations + other.buffer_creations,
            arena_point_capacity: self.arena_point_capacity.max(other.arena_point_capacity),
            arena_growths: self.arena_growths.max(other.arena_growths),
            data_changed: self.data_changed + other.data_changed,
            style_changed: self.style_changed + other.style_changed,
            line_lookups: self.line_lookups + other.line_lookups,
            frame_allocations: self.frame_allocations + other.frame_allocations,
            frame_allocated_bytes: self.frame_allocated_bytes + other.frame_allocated_bytes,
        }
    }
}

/// What each timing stage covers.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct TimingSemantics {
    /// What `prepare_ns` measures.
    pub prepare: &'static str,
    /// What `wait_ns` measures.
    pub wait: &'static str,
    /// What `total_ns` measures.
    pub total: &'static str,
    /// What the prepare split measures.
    pub split: &'static str,
    /// Whether GPU timestamps were resolved.
    pub gpu_timestamps: &'static str,
}

impl TimingSemantics {
    /// The product arms all share this boundary.
    pub const PRODUCT: Self = Self {
        prepare: "product draw call before Queue::submit: validation, geometry, resource updates and upload recording",
        wait: "CPU block until submission complete; includes driver and scheduling cost; not GPU execution time",
        total: "model update start to wait end; excludes input generation, warmup, tracing, PNG and readback",
        split: "observation-only timers inside the same prepare call; fields are disjoint and sum to prepare_ns",
        gpu_timestamps: "NOT_AVAILABLE: the product depth route exposes no timestamp pair",
    };
}

/// p50 and p95 of one sample set, in nanoseconds.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Percentiles {
    /// Sample count.
    pub n: usize,
    /// Median.
    pub p50: u64,
    /// 95th percentile by nearest rank.
    pub p95: u64,
    /// Smallest sample.
    pub min: u64,
    /// Largest sample.
    pub max: u64,
}

impl Percentiles {
    /// Compute the percentiles of one sample set.
    ///
    /// The input is sorted in place. p95 uses the nearest-rank definition.
    pub fn of(samples: &mut [u64]) -> Self {
        if samples.is_empty() {
            return Self::default();
        }
        samples.sort_unstable();
        let n = samples.len();
        let rank = |percent: usize| -> u64 {
            let index = ((percent * n).div_ceil(100)).saturating_sub(1).min(n - 1);
            samples[index]
        };
        Self {
            n,
            p50: rank(50),
            p95: rank(95),
            min: samples[0],
            max: samples[n - 1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_of_one_sample_are_that_sample() {
        let stats = Percentiles::of(&mut [42_u64]);
        assert_eq!(stats.n, 1);
        assert_eq!(stats.p50, 42);
        assert_eq!(stats.p95, 42);
    }

    #[test]
    fn p95_is_an_observed_sample() {
        let mut samples: Vec<u64> = (1..=100).collect();
        let stats = Percentiles::of(&mut samples);
        assert_eq!(stats.p50, 50);
        assert_eq!(stats.p95, 95);
        assert_eq!(stats.max, 100);
    }

    #[test]
    fn empty_samples_report_zero() {
        let stats = Percentiles::of(&mut []);
        assert_eq!(stats.n, 0);
        assert_eq!(stats.p50, 0);
    }

    #[test]
    fn counters_add_field_by_field_and_keep_capacity_maxima() {
        let a = FrameCounters {
            copies: 2,
            arena_point_capacity: 10,
            data_changed: 3,
            ..FrameCounters::default()
        };
        let b = FrameCounters {
            copies: 3,
            arena_point_capacity: 20,
            style_changed: 1,
            ..FrameCounters::default()
        };
        let sum = a.add(b);
        assert_eq!(sum.copies, 5);
        assert_eq!(sum.arena_point_capacity, 20);
        assert_eq!(sum.data_changed, 3);
        assert_eq!(sum.style_changed, 1);
    }
}
