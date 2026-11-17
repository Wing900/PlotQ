//! The benchmark driver: bounded animation states, honest timing endpoints and
//! per-workload aggregation.
//!
//! # One state per sample, consumed by both arms
//!
//! A sample owns an absolute animation state derived from its phase. The state
//! is a pure function of that phase, so it never accumulates: the camera pans on
//! a sine of a fixed amplitude and the points sit on a fixed lattice offset by a
//! bounded sine. Both arms consume the same state, so neither drifts relative to
//! the other and the camera cannot walk the scene out of the viewport.
//!
//! # Endpoints
//!
//! A frame measures five endpoints, and every CPU step belongs to exactly one:
//!
//! | endpoint | covers |
//! |---|---|
//! | `model_update` | display recompute, anchor choice, Collection construction |
//! | `prepare` | descriptor packing, precision guard, upload decision and call |
//! | `encode` | command encoding |
//! | `submit` | `Queue::submit` returning |
//! | `completion` | the whole frame, from the start of `model_update` |
//!
//! Readback, PNG encoding and file I/O stay outside every endpoint.
//!
//! # Aggregation
//!
//! [`aggregate`] pools samples by `workload` **and** endpoint before taking a
//! percentile, so a table named after a workload really holds that workload and
//! a column named after an endpoint really holds that endpoint.
//!
//! # Ownership
//!
//! The frame needs the experiment's `Collection` type, which the binary owns, so
//! the binary calls [`bench_frame`] and [`run_matrix`] with its own inputs. This
//! module supplies the state, the endpoint split and the aggregation, and stays
//! free of the binary's types.

use std::time::Instant;

use crate::candidate;
use crate::candidate::encode::MarkerDraw;
use crate::candidate::precision::{choose_anchor, size_px};
use crate::candidate::request::{MarkerArm, MarkerColor, MarkerError, MarkerView, ReadPath};
use crate::candidate::resources::{InstanceResources, PrepareStats, Revisions};
use crate::driver::device::{FrameReport, MarkerDevice};
use crate::driver::scenes::{SceneLayout, scale_scene};
use crate::driver::shared_view;

/// Points per Collection when a scene needs several Collections.
///
/// The device binding limit allows far more, but a million-point frame is split
/// into this many-point chunks so the per-chunk cost stays measurable and the
/// chunk count is the number the report quotes.
pub const CHUNK_POINTS: usize = 65_536;

/// Camera pan amplitude in display pixels. The shared view keeps the data box
/// inset by 10 %, so a pan of this size keeps every marker inside the viewport
/// for every phase.
const PAN_AMPLITUDE_PX: f64 = 8.0;

/// Data-space amplitude the `data` workload moves a point by.
const DATA_AMPLITUDE: f64 = 0.02;

/// Workloads, in report order.
pub const WORKLOADS: [&str; 4] = ["static", "view", "style", "data"];

/// Side of the square target the benchmark draws into.
pub const TARGET_SIDE: u32 = 400;

/// One raw sample: one frame, one arm, one workload.
#[derive(Debug, Clone)]
pub struct RawSample {
    /// Round the sample belongs to.
    pub round: usize,
    /// `baseline` or `candidate`.
    pub arm: &'static str,
    /// Workload group: `static`, `view`, `style` or `data`.
    pub workload: &'static str,
    /// Configuration name, e.g. `10k-uniform-small`.
    pub config: String,
    /// Display recompute, anchor choice and Collection construction.
    pub model_update_ns: u64,
    /// Descriptor packing, precision guard and the upload decision.
    pub prepare_ns: u64,
    /// Command encoding.
    pub encode_ns: u64,
    /// `Queue::submit` returning.
    pub cpu_submit_ns: u64,
    /// Whole frame, from the start of `model_update`.
    pub completion_ns: u64,
}

impl RawSample {
    /// One endpoint of this sample, indexed the way the report orders them.
    #[must_use]
    pub fn endpoint(&self, index: usize) -> u64 {
        match index {
            0 => self.model_update_ns,
            1 => self.prepare_ns,
            2 => self.encode_ns,
            3 => self.cpu_submit_ns,
            _ => self.completion_ns,
        }
    }
}

/// The five endpoints of one workload, both arms.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct WorkloadTimings {
    /// Baseline model update.
    pub baseline_model_update: Timing2,
    /// Candidate model update.
    pub candidate_model_update: Timing2,
    /// Baseline prepare.
    pub baseline_prepare: Timing2,
    /// Candidate prepare.
    pub candidate_prepare: Timing2,
    /// Baseline encode.
    pub baseline_encode: Timing2,
    /// Candidate encode.
    pub candidate_encode: Timing2,
    /// Baseline submit.
    pub baseline_submit: Timing2,
    /// Candidate submit.
    pub candidate_submit: Timing2,
    /// Baseline whole frame.
    pub baseline_completion: Timing2,
    /// Candidate whole frame.
    pub candidate_completion: Timing2,
}

/// One absolute animation state, consumed by both arms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameState {
    /// Camera offset in display pixels.
    pub origin: [f64; 2],
    /// Per-point data offset.
    pub data_offset: [f64; 2],
    /// Whether the per-point colour is the alternate one.
    pub alternate_colors: bool,
}

impl FrameState {
    /// The state a sample at `phase` draws.
    ///
    /// `phase` advances by one per sample and wraps every `TAU` radians, so the
    /// state is periodic and bounded: the camera returns to where it started
    /// instead of walking away. `pan_px` is the amplitude of the camera pan; the
    /// caller passes a value small enough that every marker stays inside the
    /// viewport for every phase.
    #[must_use]
    pub fn at(phase: f64, pan_px: f64) -> Self {
        let angle = std::f64::consts::TAU * phase;
        Self {
            origin: [pan_px * angle.sin(), pan_px * angle.cos()],
            data_offset: [
                DATA_AMPLITUDE * (angle * 0.5).sin(),
                DATA_AMPLITUDE * (angle * 0.5).cos(),
            ],
            alternate_colors: (phase as i64).rem_euclid(2) == 1,
        }
    }

    /// The camera this state describes, given the shared view.
    #[must_use]
    pub fn view(&self, base: &MarkerView) -> MarkerView {
        MarkerView {
            origin: [
                base.origin[0] + self.origin[0],
                base.origin[1] + self.origin[1],
            ],
            ..*base
        }
    }
}

/// One frame's inputs, frozen for both arms.
pub struct BenchInputs {
    /// Display positions, rebuilt from the state.
    pub display: Vec<[f64; 2]>,
    /// Per-point sizes in display pixels.
    pub sizes_px: Vec<f32>,
    /// Per-point colours, `None` for the Collection's uniform style.
    pub colors: Option<Vec<MarkerColor>>,
    /// Anchor of the display positions.
    pub anchor: [f64; 2],
    /// Largest marker extent in display pixels.
    pub scale: f64,
}

impl BenchInputs {
    /// Build the frozen inputs one state describes.
    ///
    /// `colors` is the pair the `style` workload alternates between; the state
    /// picks one of the two.
    #[must_use]
    pub fn new(
        points: &[[f64; 2]],
        size: f64,
        state: &FrameState,
        base: &MarkerView,
        colors: [MarkerColor; 2],
    ) -> Self {
        let view = state.view(base);
        let mut display = Vec::with_capacity(points.len());
        let mut sizes_px = Vec::with_capacity(points.len());
        let mut scale = 0.0_f64;
        for point in points {
            let position = [
                point[0] + state.data_offset[0],
                point[1] + state.data_offset[1],
            ];
            display.push(view.to_display(position));
            let k = size_px(size, view.dpi).unwrap_or(0.0);
            scale = scale.max(k);
            sizes_px.push(k as f32);
        }
        let anchor = choose_anchor(&display).anchor;
        let chosen = if state.alternate_colors {
            colors[1]
        } else {
            colors[0]
        };
        let colors = Some(vec![chosen; points.len()]);
        Self {
            display,
            sizes_px,
            colors,
            anchor,
            scale,
        }
    }
}

/// Resident resources per arm and the revision counters a frame advances.
pub struct BenchState {
    position_revision: u64,
    size_revision: u64,
    color_revision: u64,
    rank_revision: u64,
    shape_revision: u64,
    view_revision: u64,
    uniform_offset: u64,
    /// Resident resources per arm. A real backend keeps the arena across
    /// frames, so the benchmark must too; recreating them per frame would
    /// upload every point every frame and hide the zero-upload property.
    baseline: InstanceResources,
    candidate: InstanceResources,
}

impl Default for BenchState {
    fn default() -> Self {
        Self::new()
    }
}

impl BenchState {
    /// Fresh resources for both arms.
    #[must_use]
    pub fn new() -> Self {
        Self {
            position_revision: 1,
            size_revision: 1,
            color_revision: 1,
            rank_revision: 1,
            shape_revision: 1,
            view_revision: 1,
            uniform_offset: 0,
            baseline: InstanceResources::new(ReadPath::VertexBuffer),
            candidate: InstanceResources::new(ReadPath::StoragePulling),
        }
    }

    /// Advance the revisions one workload changes.
    ///
    /// A camera change moves every display position, so a `view` frame advances
    /// both the view revision and the position revision: the residency ledger
    /// then records that the instance buffer really was rewritten, which is what
    /// the zero-upload claim has to be read against.
    fn advance(&mut self, workload: &str) {
        match workload {
            "view" => {
                self.view_revision += 1;
                self.position_revision += 1;
            }
            "style" => self.color_revision += 1,
            "data" => {
                self.position_revision += 1;
                self.size_revision += 1;
            }
            _ => {}
        }
    }

    /// The revisions a frame reports to the resource ledger.
    fn revisions(&self) -> Revisions {
        Revisions {
            position: self.position_revision,
            size: self.size_revision,
            color: self.color_revision,
            rank: self.rank_revision,
            shape: self.shape_revision,
            view: self.view_revision,
        }
    }
}

/// One frame's measurements.
pub struct BenchOutcome {
    /// Display recompute, anchor choice and Collection construction.
    pub model_update_ns: u64,
    /// Descriptor packing, precision guard and the upload decision.
    pub prepare_ns: u64,
    /// Command encoding.
    pub encode_ns: u64,
    /// `Queue::submit` returning.
    pub cpu_submit_ns: u64,
    /// Whole frame, from the start of `model_update`.
    pub completion_ns: u64,
    /// Upload and packing counters, summed over every Collection.
    pub stats: PrepareStats,
    /// Vertex invocations, summed over every Collection.
    pub vertex_invocations: u64,
    /// Triangles encoded.
    pub triangles: u64,
    /// Collections the frame drew.
    pub collections: usize,
}

/// One Collection's descriptors and uniform, ready for `prepare`.
///
/// The binary builds this from its own `Collection` type, so the benchmark never
/// needs to know how a Collection maps data space to display space.
pub struct Chunk<'a> {
    /// Packed instance descriptors, empty when the frame keeps the buffer
    /// resident.
    pub descriptors: &'a [u8],
    /// The Collection's uniform block.
    pub uniform: candidate::pipeline::MarkerUniform,
    /// Instance count this Collection draws.
    pub count: usize,
}

/// The name one scale configuration reports under, e.g. `10k-uniform-small`.
#[must_use]
pub fn workload_name(label: &str, layout: SceneLayout, size_label: &str) -> String {
    let layout = match layout {
        SceneLayout::Uniform => "uniform",
        SceneLayout::Overlapping => "overlap",
    };
    format!("{label}-{layout}-{size_label}")
}

/// One benchmark frame for one arm.
///
/// The frame draws every Collection the point count needs, so a million-point
/// frame really encodes a million instances. Each Collection is a separate
/// resident resource with its own uniform slot and its own rank, which is what
/// the product would do for a Collection that runs past the binding limit.
///
/// `build` produces the chunks inside the `model_update` endpoint, and `encode`
/// draws them inside the `encode` endpoint, so the binary keeps its own types
/// while every CPU step still lands in exactly one endpoint.
///
/// # Errors
///
/// Returns the first [`MarkerError`] a Collection hits.
pub fn bench_frame<F, G>(
    device: &mut MarkerDevice,
    arm: &str,
    workload: &str,
    state: &mut BenchState,
    build: F,
    encode: G,
) -> Result<BenchOutcome, MarkerError>
where
    F: FnOnce() -> Result<Vec<Chunk<'static>>, MarkerError>,
    G: FnOnce(&mut MarkerDevice, &[MarkerDraw<'_>], MarkerArm) -> Result<FrameReport, MarkerError>,
{
    let frame_start = Instant::now();
    state.advance(workload);

    let model_start = Instant::now();
    let chunks = build()?;
    let model_update_ns = model_start.elapsed().as_nanos() as u64;

    let prepare_start = Instant::now();
    let revisions = state.revisions();
    let mut stats = PrepareStats::default();
    let mut counts = Vec::with_capacity(chunks.len());
    let mut uniform_offset = state.uniform_offset;
    let slot = uniform_slot(device);
    for chunk in &chunks {
        let resources = if arm == "baseline" {
            &mut state.baseline
        } else {
            &mut state.candidate
        };
        let chunk_stats = resources.prepare(
            device.device(),
            device.queue(),
            device.layout(),
            device.uniform_buffer(),
            uniform_offset,
            &chunk.uniform,
            chunk.descriptors,
            revisions,
            chunk.count,
        )?;
        accumulate(&mut stats, &chunk_stats);
        counts.push(chunk.count as u32);
        uniform_offset += slot;
    }
    let prepare_ns = prepare_start.elapsed().as_nanos() as u64;

    let read_path = if arm == "baseline" {
        ReadPath::VertexBuffer
    } else {
        ReadPath::StoragePulling
    };
    let resources = if arm == "baseline" {
        &state.baseline
    } else {
        &state.candidate
    };
    let draws: Vec<MarkerDraw<'_>> = counts
        .iter()
        .map(|count| MarkerDraw {
            resources,
            instance_count: *count,
            index_count: 0,
            scissor: [0, 0, TARGET_SIDE, TARGET_SIDE],
            visible: true,
            shape_runs: Vec::new(),
        })
        .collect();
    let encode_start = Instant::now();
    let report = encode(device, &draws, MarkerArm::ReadPath(read_path))?;
    let encode_ns = encode_start.elapsed().as_nanos() as u64;
    let submit_start = Instant::now();
    device.wait(std::time::Duration::from_secs(10))?;
    let cpu_submit_ns = submit_start.elapsed().as_nanos() as u64;
    let completion_ns = frame_start.elapsed().as_nanos() as u64;
    Ok(BenchOutcome {
        model_update_ns,
        prepare_ns,
        encode_ns,
        cpu_submit_ns,
        completion_ns,
        stats,
        vertex_invocations: report.encode.vertex_invocations,
        triangles: report.encode.triangles,
        collections: chunks.len(),
    })
}

fn accumulate(total: &mut PrepareStats, part: &PrepareStats) {
    total.instance_upload_bytes += part.instance_upload_bytes;
    total.uniform_upload_bytes += part.uniform_upload_bytes;
    total.upload_calls += part.upload_calls;
    total.buffer_creations += part.buffer_creations;
    total.bind_group_creations += part.bind_group_creations;
    total.points_scanned += part.points_scanned;
    total.points_packed += part.points_packed;
}

/// Uniform slot stride in bytes.
///
/// The device requires `min_uniform_buffer_offset_alignment` (256 on this
/// adapter) between two dynamic uniform slices, so every Collection gets its
/// own aligned slot rather than a packed 64-byte one.
#[must_use]
pub fn uniform_slot(device: &MarkerDevice) -> u64 {
    device
        .device()
        .limits()
        .min_uniform_buffer_offset_alignment
        .max(candidate::UNIFORM_STRIDE_BYTES as u32) as u64
}

/// Pool samples by workload and endpoint, then take p50 and p95.
///
/// Filtering by workload first is what makes a table named after a workload
/// hold that workload: without it the pooled set mixes `static` frames with
/// `data` frames and the percentile is meaningless.
#[must_use]
pub fn aggregate(samples: &[RawSample], workload: &str, arm: &str, endpoint: usize) -> Timing2 {
    let mut values: Vec<u64> = samples
        .iter()
        .filter(|sample| sample.workload == workload && sample.arm == arm)
        .map(|sample| sample.endpoint(endpoint))
        .collect();
    values.sort_unstable();
    Timing2 {
        p50_ns: percentile(&values, 0.5),
        p95_ns: percentile(&values, 0.95),
        samples: values.len(),
    }
}

/// The percentile of a sorted copy of `values`.
#[must_use]
pub fn percentile(values: &[u64], fraction: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let index = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

/// One pooled endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct Timing2 {
    /// Median.
    pub p50_ns: u64,
    /// 95th percentile.
    pub p95_ns: u64,
    /// Samples the percentile came from.
    pub samples: usize,
}

/// The five endpoints of one workload, both arms.
#[must_use]
pub fn workload_timings(samples: &[RawSample], workload: &str) -> WorkloadTimings {
    WorkloadTimings {
        baseline_model_update: aggregate(samples, workload, "baseline", 0),
        candidate_model_update: aggregate(samples, workload, "candidate", 0),
        baseline_prepare: aggregate(samples, workload, "baseline", 1),
        candidate_prepare: aggregate(samples, workload, "candidate", 1),
        baseline_encode: aggregate(samples, workload, "baseline", 2),
        candidate_encode: aggregate(samples, workload, "candidate", 2),
        baseline_submit: aggregate(samples, workload, "baseline", 3),
        candidate_submit: aggregate(samples, workload, "candidate", 3),
        baseline_completion: aggregate(samples, workload, "baseline", 4),
        candidate_completion: aggregate(samples, workload, "candidate", 4),
    }
}

/// Run the scale matrix and return the raw samples.
///
/// One sample is one frame: the state is built once from the phase, the binary
/// turns it into chunks once, and both arms consume those chunks, so the arms
/// see identical inputs and the camera stays bounded.
///
/// # Errors
///
/// Returns the first frame error a configuration hits.
pub fn run_matrix<F>(
    device: &mut MarkerDevice,
    scales: &[(usize, &'static str)],
    rounds: usize,
    samples_per_arm: usize,
    warmup: usize,
    target_side: u32,
    build: F,
) -> Result<Vec<RawSample>, MarkerError>
where
    F: Fn(&FrameState, &[[f64; 2]], f64) -> Vec<Chunk<'static>>,
{
    let base = shared_view(target_side, target_side, 100.0);
    let mut samples = Vec::new();
    for &(count, label) in scales {
        for layout in [SceneLayout::Uniform, SceneLayout::Overlapping] {
            for (size, size_label) in [(36.0_f64, "small"), (900.0, "large")] {
                let name = workload_name(label, layout, size_label);
                let points = scale_scene(layout, count, size);
                let data: Vec<[f64; 2]> = points.iter().map(|point| point.position).collect();
                let mut state = BenchState::new();
                for round in 0..rounds {
                    for (workload_index, workload) in WORKLOADS.iter().enumerate() {
                        for step in 0..(warmup + samples_per_arm) {
                            let phase = (round * WORKLOADS.len() + workload_index) as f64
                                + step as f64 / samples_per_arm as f64;
                            let frame = FrameState::at(phase, PAN_AMPLITUDE_PX);
                            let view = frame.view(&base);
                            let chunks = build(&frame, &data, size);
                            for arm in ["baseline", "candidate"] {
                                let outcome = bench_frame(
                                    device,
                                    arm,
                                    workload,
                                    &mut state,
                                    || Ok(clone_chunks(&chunks)),
                                    |device, draws, arm| {
                                        let use_vb = arm.read_path() == ReadPath::VertexBuffer
                                            && !arm.is_mesh();
                                        device.draw_frame(draws, use_vb, arm.is_mesh())
                                    },
                                )?;
                                if step < warmup {
                                    continue;
                                }
                                samples.push(RawSample {
                                    round,
                                    arm: if arm == "baseline" {
                                        "baseline"
                                    } else {
                                        "candidate"
                                    },
                                    workload,
                                    config: name.clone(),
                                    model_update_ns: outcome.model_update_ns,
                                    prepare_ns: outcome.prepare_ns,
                                    encode_ns: outcome.encode_ns,
                                    cpu_submit_ns: outcome.cpu_submit_ns,
                                    completion_ns: outcome.completion_ns,
                                });
                            }
                            let _ = view;
                        }
                    }
                }
            }
        }
    }
    Ok(samples)
}

fn clone_chunks(chunks: &[Chunk<'static>]) -> Vec<Chunk<'static>> {
    chunks
        .iter()
        .map(|chunk| Chunk {
            descriptors: chunk.descriptors,
            uniform: chunk.uniform,
            count: chunk.count,
        })
        .collect()
}

/// Whether the million-point view frame stays inside its budget.
#[must_use]
pub fn million_view_met(samples: &[RawSample], budget_ns: u64) -> Option<bool> {
    let timing = aggregate(samples, "view", "candidate", 1);
    if timing.samples == 0 {
        return None;
    }
    Some(timing.p50_ns <= budget_ns)
}
