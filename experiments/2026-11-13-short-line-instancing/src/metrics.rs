//! Per-frame timing and resource counters.
//!
//! Every arm records the same stage names, but the stage boundaries are not
//! identical across arms. [`TimingSemantics`] states them per row so a reader
//! never has to guess:
//!
//! - `c0` / `c0-opaque` report the product's own `pack` and `submit` timings.
//!   The product does not time its render encoding, so `encode` is derived as
//!   `draw total - pack - submit`. The product's `submit` is the `Queue::submit`
//!   call alone.
//! - `e1` / `e2` time encoder creation, pass encoding and `finish` as `encode`,
//!   and only the `Queue::submit` call as `submit`. That matches the product
//!   boundary.
//!
//! `wait` is the CPU block until the last submission completes. It includes
//! driver, scheduling and callback cost and can miss GPU work that finished
//! before `submit` returned. It is not GPU execution time.
//!
//! Upload bytes are split by source. `c0` can only report the split from
//! `LineDrawStats`; its `DepthFrameReport.upload_bytes` is a single total over
//! points, run ids, uniform, dash and curve. `e1`/`e2` report point and
//! descriptor bytes from their own upload calls.

use serde::Serialize;

/// Nanoseconds spent in each frame stage.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameTiming {
    /// Scene update and commit.
    pub update_ns: u64,
    /// Line preparation and anchor/point extraction.
    pub prepare_ns: u64,
    /// Descriptor packing and batch planning.
    pub pack_ns: u64,
    /// `Queue::write_buffer` calls.
    pub upload_ns: u64,
    /// Encoder creation, render pass encoding and `finish` (experiment arms),
    /// or the derived remainder of the product draw call.
    pub encode_ns: u64,
    /// `Queue::submit` alone.
    pub submit_ns: u64,
    /// CPU block until the last submission completes. Not GPU time.
    pub wait_ns: u64,
    /// Whole frame, from update start to wait end.
    pub total_ns: u64,
}

/// Per-frame resource and work counters.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct FrameCounters {
    /// Draw calls issued.
    pub draws: u64,
    /// Render passes begun.
    pub passes: u64,
    /// MSAA resolves.
    pub resolves: u64,
    /// Queue submissions.
    pub submits: u64,
    /// Bind groups bound.
    pub bind_group_sets: u64,
    /// Viewports set.
    pub viewport_sets: u64,
    /// Scissor rectangles set.
    pub scissor_sets: u64,
    /// Point bytes written this frame.
    pub point_upload_bytes: u64,
    /// Run-id bytes written this frame. Product arms only.
    pub run_id_upload_bytes: u64,
    /// Uniform bytes written this frame. Product arms only.
    pub uniform_upload_bytes: u64,
    /// Descriptor bytes written this frame. Product arms only.
    pub descriptor_upload_bytes: u64,
    /// Solid line draws the per-artist encoder issued inside an On frame.
    ///
    /// Zero means every slot went through an instanced batch; a non-zero value
    /// names slots that still read the per-line uniform, run ids and points.
    pub legacy_line_draws: u64,
    /// Whole-frame upload total as the product reports it.
    ///
    /// This is `DepthFrameReport.upload_bytes`, which sums points, run ids,
    /// uniform, dash and curve. It is not a point-only figure.
    pub frame_upload_bytes: u64,
    /// Input points scanned this frame.
    pub scanned_points: u64,
    /// Artists inside the instanced support range.
    pub supported: u64,
    /// Artists outside the instanced range but inside the depth route.
    pub legacy: u64,
    /// Artists outside the depth route; a non-zero value rejects the frame.
    pub frame_rejected: u64,
    /// Commands planned (batches plus legacy commands).
    pub batches: u64,
    /// `Command::Batch` entries in the planned stream.
    pub batch_commands: u64,
    /// `Command::Legacy` entries in the planned stream.
    pub legacy_commands: u64,
    /// Buffers created this frame.
    pub buffer_creations: u64,
    /// Bind groups created this frame.
    pub bind_group_creations: u64,
    /// Bytes reserved by the attachments.
    pub reserved_bytes: u64,
    /// Buffer growth events this frame.
    pub growths: u64,
    /// Allocations made inside the timed pack phase, when the counting
    /// allocator is compiled in.
    pub pack_allocations: Option<u64>,
    /// Bytes allocated inside the timed pack phase, when the counting
    /// allocator is compiled in.
    pub pack_alloc_bytes: Option<u64>,
    /// GPU time around the render pass, when timestamp queries are available.
    pub gpu_timestamp_ns: Option<u64>,
}

/// What each arm's timing stage actually covers.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct TimingSemantics {
    /// What `submit_ns` measures.
    pub submit: &'static str,
    /// What `encode_ns` measures.
    pub encode: &'static str,
    /// What `wait_ns` measures.
    pub wait: &'static str,
    /// Whether GPU timestamps were resolved for this row.
    pub gpu_timestamps: &'static str,
}

impl TimingSemantics {
    /// Product arms: `pack`/`submit` come from the product, `encode` is derived.
    pub const PRODUCT: Self = Self {
        submit: "product cpu.submit: the Queue::submit call alone",
        encode: "derived: product draw total minus product pack and submit",
        wait: "CPU block until submission complete; includes driver and scheduling cost; not GPU execution time",
        gpu_timestamps: "NOT_RUN: the product depth route exposes no timestamp pair",
    };

    /// Experiment arms: every stage is timed at its own boundary.
    pub const EXPERIMENT: Self = Self {
        submit: "Queue::submit call alone; encoder.finish() is timed in encode",
        encode: "encoder creation + render pass encoding + encoder.finish()",
        wait: "CPU block until submission complete; includes driver and scheduling cost; not GPU execution time",
        gpu_timestamps: "resolved outside the timed region when --gpu-timestamps is set",
    };
}

/// One counter's provenance.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CounterSource {
    /// Result-row field name.
    pub field: &'static str,
    /// Where the value comes from.
    pub source: &'static str,
    /// Whether the source actually populates the field on this arm.
    pub wired: bool,
}

/// Product-arm counter provenance.
///
/// Fields marked `wired: false` default to zero because the product does not
/// report them. A zero there is an absence of measurement, not a measurement of
/// zero work.
pub const PRODUCT_COUNTER_SOURCES: &[CounterSource] = &[
    CounterSource {
        field: "draws",
        source: "DepthFrameReport.line_draws",
        wired: true,
    },
    CounterSource {
        field: "passes",
        source: "DepthFrameReport.color_passes",
        wired: true,
    },
    CounterSource {
        field: "resolves",
        source: "DepthFrameReport.resolves",
        wired: true,
    },
    CounterSource {
        field: "submits",
        source: "DepthFrameReport.submits",
        wired: true,
    },
    CounterSource {
        field: "viewport_sets",
        source: "DepthFrameReport.slots_total",
        wired: true,
    },
    CounterSource {
        field: "scissor_sets",
        source: "LineEncodeStats.scissor_sets",
        wired: true,
    },
    CounterSource {
        field: "point_upload_bytes",
        source: "LineDrawStats.point_upload_bytes",
        wired: true,
    },
    CounterSource {
        field: "run_id_upload_bytes",
        source: "LineDrawStats.run_id_upload_bytes",
        wired: true,
    },
    CounterSource {
        field: "uniform_upload_bytes",
        source: "LineDrawStats.uniform_upload_bytes",
        wired: true,
    },
    CounterSource {
        field: "frame_upload_bytes",
        source: "DepthFrameReport.upload_bytes: points + run ids + uniform + dash + curve",
        wired: true,
    },
    CounterSource {
        field: "scanned_points",
        source: "LineDrawStats.data_point_scans",
        wired: true,
    },
    CounterSource {
        field: "supported",
        source: "DepthFrameReport.slots_drawn",
        wired: true,
    },
    CounterSource {
        field: "buffer_creations",
        source: "LineDrawStats.buffer_creations",
        wired: true,
    },
    CounterSource {
        field: "batches",
        source: "LineEncodeStats.slots_total",
        wired: true,
    },
    CounterSource {
        field: "reserved_bytes",
        source: "DepthFrameReport.target_bytes",
        wired: true,
    },
    CounterSource {
        field: "bind_group_sets",
        source: "not reported by the product",
        wired: false,
    },
    CounterSource {
        field: "bind_group_creations",
        source: "not reported by the product",
        wired: false,
    },
    CounterSource {
        field: "legacy",
        source: "not reported by the product",
        wired: false,
    },
    CounterSource {
        field: "frame_rejected",
        source: "not reported by the product",
        wired: false,
    },
    CounterSource {
        field: "growths",
        source: "not reported by the product",
        wired: false,
    },
];

/// Experiment-arm counter provenance.
pub const EXPERIMENT_COUNTER_SOURCES: &[CounterSource] = &[
    CounterSource {
        field: "draws",
        source: "commands whose scissor is non-empty",
        wired: true,
    },
    CounterSource {
        field: "passes",
        source: "one render pass per frame",
        wired: true,
    },
    CounterSource {
        field: "resolves",
        source: "one MSAA resolve per frame",
        wired: true,
    },
    CounterSource {
        field: "submits",
        source: "one Queue::submit per frame",
        wired: true,
    },
    CounterSource {
        field: "bind_group_sets",
        source: "one set_bind_group per frame",
        wired: true,
    },
    CounterSource {
        field: "viewport_sets",
        source: "one set_viewport per frame",
        wired: true,
    },
    CounterSource {
        field: "scissor_sets",
        source: "one set_scissor_rect per drawn command",
        wired: true,
    },
    CounterSource {
        field: "point_upload_bytes",
        source: "ExperimentRenderer::upload_points point_bytes",
        wired: true,
    },
    CounterSource {
        field: "descriptor_upload_bytes",
        source: "DepthFrameReport.instanced_upload_bytes",
        wired: true,
    },
    CounterSource {
        field: "legacy_line_draws",
        source: "DepthFrameReport.legacy_line_draws",
        wired: true,
    },
    CounterSource {
        field: "scanned_points",
        source: "sum of PrepareOutcome.scanned_points",
        wired: true,
    },
    CounterSource {
        field: "supported",
        source: "artists classified Instanced",
        wired: true,
    },
    CounterSource {
        field: "legacy",
        source: "artists classified Legacy",
        wired: true,
    },
    CounterSource {
        field: "frame_rejected",
        source: "artists classified FrameReject",
        wired: true,
    },
    CounterSource {
        field: "batches",
        source: "planned commands (batches plus legacy commands)",
        wired: true,
    },
    CounterSource {
        field: "buffer_creations",
        source: "ExperimentRenderer buffer_creations delta",
        wired: true,
    },
    CounterSource {
        field: "bind_group_creations",
        source: "ExperimentRenderer bind_group_creations delta",
        wired: true,
    },
    CounterSource {
        field: "growths",
        source: "ExperimentRenderer growths delta",
        wired: true,
    },
    CounterSource {
        field: "reserved_bytes",
        source: "ExperimentRenderer target_bytes",
        wired: true,
    },
    CounterSource {
        field: "run_id_upload_bytes",
        source: "the experiment has no run-id buffer",
        wired: false,
    },
    CounterSource {
        field: "uniform_upload_bytes",
        source: "the experiment has no per-artist uniform buffer",
        wired: false,
    },
    CounterSource {
        field: "frame_upload_bytes",
        source: "the experiment reports per-buffer bytes instead",
        wired: false,
    },
];
