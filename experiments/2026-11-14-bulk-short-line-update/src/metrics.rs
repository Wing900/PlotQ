//! Per-frame timing and resource counters.
//!
//! Every arm records the same stage names and the same endpoint:
//!
//! ```text
//! update -> prepare -> encode -> submit -> wait
//! ```
//!
//! `total_ns` is the primary endpoint: from the first model commit to the end
//! of the wait for this frame's submission. It excludes input generation,
//! process start, warmup, tracing, PNG/disk writes and pixel readback.
//!
//! `wait` is a CPU block, not GPU execution time. It includes driver,
//! scheduling and callback cost, so it must never be reported as GPU render
//! time.

use serde::Serialize;

/// Nanoseconds spent in each frame stage.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameTiming {
    /// Model commits for this frame.
    pub update_ns: u64,
    /// Prepare: validation, geometry, resource updates and upload recording.
    pub prepare_ns: u64,
    /// Encoder creation, pass encoding and `finish`.
    pub encode_ns: u64,
    /// The `Queue::submit` call alone.
    pub submit_ns: u64,
    /// Prepare and pack inside `encode_ns`, reported separately so the stage
    /// chart can show it. Equal to `prepare_ns`.
    pub pack_ns: u64,
    /// CPU block until this submission completes.
    pub wait_ns: u64,
    /// Whole frame, update start to wait end. The primary endpoint.
    pub total_ns: u64,
}

/// Per-frame resource and work counters.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameCounters {
    /// Draw calls encoded.
    pub draws: u64,
    /// Render passes begun.
    pub passes: u64,
    /// MSAA resolves encoded.
    pub resolves: u64,
    /// Queue submissions.
    pub submits: u64,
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
    /// Bytes the upload flush actually copied, including merged padding.
    pub copied_bytes: u64,
    /// Bytes the frame asked to change, before any merge.
    pub requested_bytes: u64,
    /// Bytes the flush would copy, including owned bytes a merge pulled in.
    pub uploaded_bytes: u64,
    /// Bytes an instanced batch made unnecessary this frame.
    pub skipped_bytes: u64,
    /// Bytes that were merged in only because they sit between two dirty
    /// windows and are owned.
    pub over_upload_bytes: u64,
    /// Bytes that could not be merged because an unowned gap separated them.
    pub unowned_gap_bytes: u64,
    /// Point spans emitted by merged point uploads this frame.
    pub merged_point_spans: u64,
    /// Slots the frame drew through an instanced batch.
    pub instanced_slots: u64,
    /// Slots the frame drew through the per-artist encoder.
    pub legacy_slots: u64,
    /// Buffers created this frame.
    pub buffer_creations: u64,
    /// Bytes reserved by the color, depth and resolve attachments.
    pub reserved_bytes: u64,
    /// Arena point capacity in points after this frame.
    pub arena_point_capacity: u64,
    /// Arena growths so far.
    pub arena_growths: u64,
    /// Artists whose coordinates this frame replaced.
    pub data_changed: u64,
    /// Artists whose style this frame replaced.
    pub style_changed: u64,
}

impl FrameCounters {
    /// Sum two counter sets, for whole-run totals.
    pub fn add(self, other: Self) -> Self {
        Self {
            draws: self.draws + other.draws,
            passes: self.passes + other.passes,
            resolves: self.resolves + other.resolves,
            submits: self.submits + other.submits,
            copies: self.copies + other.copies,
            writes: self.writes + other.writes,
            point_upload_bytes: self.point_upload_bytes + other.point_upload_bytes,
            run_id_upload_bytes: self.run_id_upload_bytes + other.run_id_upload_bytes,
            uniform_upload_bytes: self.uniform_upload_bytes + other.uniform_upload_bytes,
            descriptor_upload_bytes: self.descriptor_upload_bytes + other.descriptor_upload_bytes,
            copied_bytes: self.copied_bytes + other.copied_bytes,
            requested_bytes: self.requested_bytes + other.requested_bytes,
            uploaded_bytes: self.uploaded_bytes + other.uploaded_bytes,
            skipped_bytes: self.skipped_bytes + other.skipped_bytes,
            over_upload_bytes: self.over_upload_bytes + other.over_upload_bytes,
            unowned_gap_bytes: self.unowned_gap_bytes + other.unowned_gap_bytes,
            merged_point_spans: self.merged_point_spans + other.merged_point_spans,
            instanced_slots: self.instanced_slots + other.instanced_slots,
            legacy_slots: self.legacy_slots + other.legacy_slots,
            buffer_creations: self.buffer_creations + other.buffer_creations,
            reserved_bytes: self.reserved_bytes.max(other.reserved_bytes),
            arena_point_capacity: self.arena_point_capacity.max(other.arena_point_capacity),
            arena_growths: self.arena_growths.max(other.arena_growths),
            data_changed: self.data_changed + other.data_changed,
            style_changed: self.style_changed + other.style_changed,
        }
    }
}

/// What each arm's timing stage covers.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct TimingSemantics {
    /// What `prepare_ns` measures.
    pub prepare: &'static str,
    /// What `wait_ns` measures.
    pub wait: &'static str,
    /// What `total_ns` measures.
    pub total: &'static str,
    /// Whether GPU timestamps were resolved.
    pub gpu_timestamps: &'static str,
}

impl TimingSemantics {
    /// The product arms all share this boundary.
    pub const PRODUCT: Self = Self {
        prepare: "product draw call before Queue::submit: validation, geometry, resource updates and upload recording",
        wait: "CPU block until submission complete; includes driver and scheduling cost; not GPU execution time",
        total: "model update start to wait end; excludes input generation, warmup, tracing, PNG and readback",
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
    /// The input is sorted in place. p95 uses the nearest-rank definition, so
    /// it is always an observed sample and never an average of two samples.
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
        let mut samples = [42_u64];
        let stats = Percentiles::of(&mut samples);
        assert_eq!(stats.n, 1);
        assert_eq!(stats.p50, 42);
        assert_eq!(stats.p95, 42);
    }

    #[test]
    fn p95_is_an_observed_sample_not_an_average() {
        let mut samples: Vec<u64> = (1..=100).collect();
        let stats = Percentiles::of(&mut samples);
        assert_eq!(stats.p50, 50);
        assert_eq!(stats.p95, 95);
        assert_eq!(stats.max, 100);
    }

    #[test]
    fn empty_samples_report_zero() {
        let mut samples: [u64; 0] = [];
        let stats = Percentiles::of(&mut samples);
        assert_eq!(stats.n, 0);
        assert_eq!(stats.p50, 0);
    }

    #[test]
    fn counters_add_field_by_field_and_keep_capacity_maxima() {
        let left = FrameCounters {
            copies: 3,
            arena_point_capacity: 1024,
            arena_growths: 1,
            ..FrameCounters::default()
        };
        let right = FrameCounters {
            copies: 4,
            arena_point_capacity: 2048,
            arena_growths: 2,
            ..FrameCounters::default()
        };
        let sum = left.add(right);
        assert_eq!(sum.copies, 7);
        assert_eq!(sum.arena_point_capacity, 2048);
        assert_eq!(sum.arena_growths, 2);
    }
}
