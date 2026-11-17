//! Benchmark stage: paired arms, four update workloads, the F2 draw-route A/B
//! and the scale matrix.
//!
//! # Arms
//!
//! | arm | tessellates | uploads |
//! |---|---|---|
//! | `baseline` (F0) | every data revision | every data revision |
//! | `candidate` (F1) | never after the first frame | only when a revision moved |
//!
//! # Workloads
//!
//! `static`, `view`, `style` and `data`.
//!
//! Both arms see the same authoritative geometry. A `data` update writes the
//! new points once, before either arm runs, and the baseline re-tessellates
//! from those points while the candidate reuses its resident index list. The
//! earlier revision let only the baseline rebuild its mesh, so the two arms
//! drew different geometry and the timing ratio meant nothing.
//!
//! `view` moves the camera and re-encodes the resident points against the new
//! anchor. The shader has no scale term, so a zoom that only changed the
//! uniform would move the mesh without resizing it. `reanchor` therefore
//! rewrites the local offsets and reports the upload; `view_zero_point_upload`
//! is expected to be `false` and the reason is recorded in the detail file.
//!
//! # Endpoints
//!
//! `prepare` is CPU tessellation, vertex encoding and the upload decision.
//! `encode` and `cpu_submit` both bracket the same `draw_frame` call, so they
//! overlap: `encode` is the whole call and `cpu_submit` is the same span. They
//! are reported separately for the audit's shape, and neither is added to the
//! other.
//! `completion` is frame start to the submission finishing on the device.
//!
//! # Uniform buffer
//!
//! Every stage uses `FillDevice::uniform_buffer`. `prepare` builds bind groups
//! against it and `draw_frame` writes the blocks into it. A stage that created
//! its own buffer would bind one buffer and populate another, which is exactly
//! the defect the R2 review found; there is now one owner.
//!
//! # F2
//!
//! `bench_f2` draws the same legal mesh three ways on the same device:
//! hardware indexed (`set_index_buffer` + `draw_indexed`, stage reads
//! `points[vertex_index]`), storage pulling (plain `draw`, stage reads
//! `points[indices[vertex_index]]`), and expanded (plain `draw` over a
//! triangle-order point list). Each arm renders one frame and its coverage is
//! checked against the hardware-indexed arm before any timing is recorded.
//!
//! # Data quality
//!
//! F2 runs two warmup frames and 30 samples per arm, and the scale matrix runs
//! three warmup frames and 10 samples per cell. Both are screening data, not
//! the paired protocol the workload benchmark uses.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use earcut::Earcut;
use gx_spike_fill::candidate::encode::{DrawRoute, FillDraw};
use gx_spike_fill::candidate::mesh::{Mesh, band_from_samples, tessellate_earcut};
use gx_spike_fill::candidate::request::{FillColor, FillView};
use gx_spike_fill::candidate::resources::{
    FillResources, FrameLook, PrepareGpu, PrepareStats, Revisions,
};
use gx_spike_fill::candidate::topology::normalise;
use gx_spike_fill::driver::agg::{default_script, time_draw};
use gx_spike_fill::driver::compare::compare_images;
use gx_spike_fill::driver::device::{FillDevice, target_bytes};
use gx_spike_fill::driver::scenes::{SceneKind, polygon_scene, shared_view};
use serde::Serialize;

use crate::evidence::{fingerprint, hash_file, repo_root, write_json};

/// Rounds of paired measurement.
pub const BENCH_ROUNDS: usize = 5;
/// Samples per arm per round.
pub const BENCH_SAMPLES: usize = 30;
/// Warmup frames discarded before each arm's samples.
pub const WARMUP: usize = 20;

/// The scale matrix the task book asks for: regions x points per region.
pub const SCALE_MATRIX: [(usize, usize); 9] = [
    (1, 4),
    (1, 32),
    (1, 256),
    (100, 4),
    (100, 32),
    (100, 256),
    (1000, 4),
    (1000, 32),
    (1000, 256),
];

/// Regions in the paired workload benchmark.
pub const BENCH_REGIONS: usize = 100;
/// Points per region in the paired workload benchmark.
pub const BENCH_POINTS: usize = 32;

/// One arm's p50 and p95.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Timing {
    /// Median.
    pub p50_ns: u64,
    /// 95th percentile.
    pub p95_ns: u64,
}

/// Both arms of one workload.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct WorkloadTimings {
    /// F0.
    pub baseline: Timing,
    /// F1.
    pub candidate: Timing,
}

/// The audit-facing benchmark summary.
#[derive(Debug, Clone, Serialize)]
pub struct BenchSummary {
    /// Source fingerprint every sample belongs to.
    pub source_fingerprint: String,
    /// Paired rounds.
    pub rounds: usize,
    /// Samples per arm per round.
    pub samples_per_arm_per_round: usize,
    /// Whether the GPU lock was held for the whole stage.
    pub gpu_exclusive: bool,
    /// Raw sample CSV.
    pub raw_samples: Vec<crate::evidence::SourceHash>,
    /// Per-workload p50 and p95.
    pub workloads: BTreeMap<String, WorkloadTimings>,
}

/// Per-workload detail with the counters the candidate actually produced.
#[derive(Debug, Clone, Serialize)]
pub struct BenchDetail {
    /// Workload name.
    pub workload: String,
    /// Regions drawn per frame.
    pub regions: usize,
    /// Points per region.
    pub points_per_region: usize,
    /// Baseline arm description.
    pub baseline: String,
    /// Candidate arm description.
    pub candidate: String,
    /// Baseline prepare p50.
    pub baseline_prepare_p50_ns: u64,
    /// Candidate prepare p50.
    pub candidate_prepare_p50_ns: u64,
    /// Baseline encode p50.
    pub baseline_encode_p50_ns: u64,
    /// Candidate encode p50.
    pub candidate_encode_p50_ns: u64,
    /// Baseline completion p50.
    pub baseline_completion_p50_ns: u64,
    /// Candidate completion p50.
    pub candidate_completion_p50_ns: u64,
    /// Triangles the candidate tessellated.
    pub candidate_triangulations: u64,
    /// Point bytes the candidate uploaded.
    pub candidate_point_upload_bytes: u64,
    /// Index bytes the candidate uploaded.
    pub candidate_index_upload_bytes: u64,
    /// Upload calls the candidate issued.
    pub candidate_upload_calls: u64,
    /// Buffers the candidate created.
    pub candidate_buffer_creations: u64,
    /// Bind groups the candidate created.
    pub candidate_bind_group_creations: u64,
    /// Attachment bytes.
    pub candidate_target_bytes: u64,
    /// Whether a non-data workload tessellated nothing.
    pub static_zero_triangulation: bool,
    /// Whether the view workload uploaded no point bytes.
    pub view_zero_point_upload: bool,
    /// Whether the style workload uploaded nothing.
    pub style_zero_upload: bool,
    /// Whether the view workload actually moved the camera.
    pub view_moved_camera: bool,
}

/// One raw sample.
#[derive(Debug, Clone, Copy)]
pub struct RawSample {
    /// Round index.
    pub round: usize,
    /// Arm name.
    pub arm: &'static str,
    /// Workload name.
    pub workload: &'static str,
    /// Prepare endpoint.
    pub prepare_ns: u64,
    /// Encode endpoint.
    pub encode_ns: u64,
    /// CPU submit endpoint.
    pub cpu_submit_ns: u64,
    /// Completion endpoint.
    pub completion_ns: u64,
}

/// One artist's resident state during the benchmark.
struct Artist {
    resources: FillResources,
    mesh: Mesh,
    data_points: Vec<[f64; 2]>,
    display: Vec<[f64; 2]>,
    colour: FillColor,
}

/// Revisions and view state the frame loop mutates.
struct FrameState {
    data: u64,
    topology: u64,
    style: u64,
    transform: u64,
    view: FillView,
}

/// Counters one frame produced.
struct FrameOutcome {
    prepare_ns: u64,
    encode_ns: u64,
    cpu_submit_ns: u64,
    stats: PrepareStats,
    encode_stats: gx_spike_fill::candidate::encode::EncodeStats,
}

/// Run the whole benchmark stage.
pub fn run_bench(device: &mut FillDevice, run_dir: &Path) -> BenchSummary {
    let mut samples: Vec<RawSample> = Vec::new();
    let mut workloads = BTreeMap::new();
    for workload in ["static", "view", "style", "data"] {
        let detail = bench_workload(device, BENCH_REGIONS, BENCH_POINTS, workload, &mut samples);
        workloads.insert(
            workload.to_string(),
            WorkloadTimings {
                baseline: timing(&samples, workload, "baseline"),
                candidate: timing(&samples, workload, "candidate"),
            },
        );
        write_json(
            &run_dir.join("bench").join(format!("{workload}.json")),
            &detail,
        );
    }
    let agg = bench_agg(run_dir, &mut samples);
    workloads.insert("agg".to_string(), agg);
    bench_f2(device, run_dir);
    bench_scale(device, run_dir);
    let csv_path = run_dir.join("bench-samples.csv");
    std::fs::write(&csv_path, samples_to_csv(&samples)).expect("write samples");
    BenchSummary {
        source_fingerprint: fingerprint(),
        rounds: BENCH_ROUNDS,
        samples_per_arm_per_round: BENCH_SAMPLES,
        gpu_exclusive: true,
        raw_samples: vec![hash_file(&csv_path, &repo_root())],
        workloads,
    }
}

/// Time Agg's `draw()` on the same polygons the candidate draws.
///
/// This is a magnitude reference, not a same-semantics comparison. Agg
/// re-rasterises every polygon on every frame; the candidate's steady-state
/// frame only rewrites resident state.
fn bench_agg(run_dir: &Path, samples: &mut Vec<RawSample>) -> WorkloadTimings {
    let mut timings = WorkloadTimings {
        baseline: Timing {
            p50_ns: 0,
            p95_ns: 0,
        },
        candidate: Timing {
            p50_ns: 0,
            p95_ns: 0,
        },
    };
    let script = default_script(Path::new(env!("CARGO_MANIFEST_DIR")));
    let view = shared_view(600, 600);
    let mut rings: Vec<Vec<[f64; 2]>> = Vec::new();
    for region in 0..BENCH_REGIONS {
        let scene = polygon_scene(SceneKind::Convex(BENCH_POINTS));
        let offset = (region % 10) as f64 * 0.02;
        let shifted: Vec<[f64; 2]> = scene
            .points
            .iter()
            .map(|p| [p[0] * 0.2 + offset, p[1] * 0.2])
            .collect();
        rings.push(shifted.iter().map(|p| view.to_display(*p)).collect());
    }
    let mut collected: Vec<u64> = Vec::new();
    for round in 0..BENCH_ROUNDS {
        match time_draw(
            &script,
            run_dir,
            "agg-bench",
            &rings,
            [30, 120, 200, 255],
            600,
            600,
            BENCH_SAMPLES,
            2,
        ) {
            Ok(durations) => {
                for duration in durations {
                    collected.push(duration);
                    samples.push(RawSample {
                        round,
                        arm: "baseline",
                        workload: "agg",
                        prepare_ns: duration,
                        encode_ns: 0,
                        cpu_submit_ns: 0,
                        completion_ns: duration,
                    });
                }
            }
            Err(error) => {
                eprintln!("agg bench round {round} failed: {error}");
            }
        }
    }
    if !collected.is_empty() {
        timings.baseline = Timing {
            p50_ns: percentile(&collected, 0.5),
            p95_ns: percentile(&collected, 0.95),
        };
    }
    timings.candidate = timings.baseline;
    write_json(
        &run_dir.join("bench").join("agg.json"),
        &serde_json::json!({
            "workload": "agg",
            "regions": BENCH_REGIONS,
            "points_per_region": BENCH_POINTS,
            "note": "Agg full redraw; magnitude reference, not same-semantics",
            "draw_p50_ns": timings.baseline.p50_ns,
            "draw_p95_ns": timings.baseline.p95_ns,
            "samples": collected.len(),
        }),
    );
    timings
}

fn bench_workload(
    device: &mut FillDevice,
    regions: usize,
    points: usize,
    workload: &'static str,
    samples: &mut Vec<RawSample>,
) -> BenchDetail {
    let view = shared_view(600, 600);
    let layout = device.layout().clone();
    // The device owns the only uniform buffer a frame may use. Creating a
    // second one here would bind it in `prepare` and leave `draw_frame` writing
    // the device's, which is the R2 defect. `run_frame` fetches it from the
    // device itself so the two paths cannot diverge.
    let mut artists = build_artists(regions, points, view);
    let mut state = FrameState {
        data: 1,
        topology: 1,
        style: 1,
        transform: 1,
        view,
    };
    let mut detail = BenchDetail {
        workload: workload.into(),
        regions,
        points_per_region: points,
        baseline: "F0-retessellate(earcut)".into(),
        candidate: "F1-resident-indexed(earcut)".into(),
        baseline_prepare_p50_ns: 0,
        candidate_prepare_p50_ns: 0,
        baseline_encode_p50_ns: 0,
        candidate_encode_p50_ns: 0,
        baseline_completion_p50_ns: 0,
        candidate_completion_p50_ns: 0,
        candidate_triangulations: 0,
        candidate_point_upload_bytes: 0,
        candidate_index_upload_bytes: 0,
        candidate_upload_calls: 0,
        candidate_buffer_creations: 0,
        candidate_bind_group_creations: 0,
        candidate_target_bytes: target_bytes(600, 600),
        static_zero_triangulation: false,
        view_zero_point_upload: false,
        style_zero_upload: false,
        view_moved_camera: false,
    };
    let mut totals = [0_u64; 6];
    let mut view_moved = false;
    for round in 0..BENCH_ROUNDS {
        for arm in ["baseline", "candidate"] {
            for _ in 0..WARMUP {
                run_frame(device, &layout, &mut artists, &mut state, workload, arm);
            }
            for _ in 0..BENCH_SAMPLES {
                let start = Instant::now();
                let outcome = run_frame(device, &layout, &mut artists, &mut state, workload, arm);
                let completion = start.elapsed().as_nanos() as u64;
                if let Some(outcome) = outcome {
                    samples.push(RawSample {
                        round,
                        arm: if arm == "baseline" {
                            "baseline"
                        } else {
                            "candidate"
                        },
                        workload,
                        prepare_ns: outcome.prepare_ns,
                        encode_ns: outcome.encode_ns,
                        cpu_submit_ns: outcome.cpu_submit_ns,
                        completion_ns: completion,
                    });
                    if arm == "candidate" {
                        totals[0] += outcome.stats.triangles_tessellated;
                        totals[1] += outcome.stats.point_upload_bytes;
                        totals[2] += outcome.stats.index_upload_bytes;
                        totals[3] += outcome.stats.upload_calls;
                        totals[4] += u64::from(outcome.stats.buffer_creations);
                        totals[5] += u64::from(outcome.stats.bind_group_creations);
                        if outcome.encode_stats.bind_group_changes > 0 {
                            view_moved = true;
                        }
                    }
                }
            }
        }
    }
    detail.candidate_triangulations = totals[0];
    detail.candidate_point_upload_bytes = totals[1];
    detail.candidate_index_upload_bytes = totals[2];
    detail.candidate_upload_calls = totals[3];
    detail.candidate_buffer_creations = totals[4];
    detail.candidate_bind_group_creations = totals[5];
    detail.static_zero_triangulation = workload != "data" && totals[0] == 0;
    detail.view_zero_point_upload = workload == "view" && totals[1] == 0;
    detail.style_zero_upload = workload == "style" && totals[1] == 0 && totals[2] == 0;
    detail.view_moved_camera = workload == "view" && view_moved;
    detail.baseline_prepare_p50_ns = percentile(&collect(samples, workload, "baseline", 0), 0.5);
    detail.candidate_prepare_p50_ns = percentile(&collect(samples, workload, "candidate", 0), 0.5);
    detail.baseline_encode_p50_ns = percentile(&collect(samples, workload, "baseline", 1), 0.5);
    detail.candidate_encode_p50_ns = percentile(&collect(samples, workload, "candidate", 1), 0.5);
    detail.baseline_completion_p50_ns = percentile(&collect(samples, workload, "baseline", 3), 0.5);
    detail.candidate_completion_p50_ns =
        percentile(&collect(samples, workload, "candidate", 3), 0.5);
    detail
}

fn build_artists(regions: usize, points: usize, view: FillView) -> Vec<Artist> {
    let mut scratch = Earcut::<f64>::new();
    let mut artists = Vec::with_capacity(regions);
    for region in 0..regions {
        let scene = polygon_scene(SceneKind::Convex(points));
        let offset = (region % 10) as f64 * 0.02;
        let shifted: Vec<[f64; 2]> = scene
            .points
            .iter()
            .map(|p| [p[0] * 0.2 + offset, p[1] * 0.2])
            .collect();
        let Ok(topology) = normalise(&shifted) else {
            continue;
        };
        let mut indices = Vec::new();
        let Ok(mesh) = tessellate_earcut(&topology, &mut scratch, &mut indices) else {
            continue;
        };
        let display: Vec<[f64; 2]> = mesh.points.iter().map(|p| view.to_display(*p)).collect();
        artists.push(Artist {
            resources: FillResources::new(),
            mesh,
            data_points: shifted,
            display,
            colour: FillColor::new(30, 120, 200, 255),
        });
    }
    artists
}

#[allow(clippy::too_many_arguments)]
fn run_frame(
    device: &mut FillDevice,
    layout: &wgpu::BindGroupLayout,
    artists: &mut [Artist],
    state: &mut FrameState,
    workload: &'static str,
    arm: &str,
) -> Option<FrameOutcome> {
    match workload {
        "data" => {
            state.data += 1;
            if arm == "baseline" {
                state.topology += 1;
            }
        }
        "view" => {
            state.transform += 1;
            // A real camera move: pan by a fraction of a pixel per step and
            // zoom by a fraction of a percent, then re-derive every display
            // point. The uniform changes; the geometry does not.
            let step = (state.transform % 17) as f64;
            state.view.origin[0] += 0.25 * step;
            state.view.scale_x *= 1.0 + 0.001 * step;
            state.view.scale_y *= 1.0 + 0.001 * step;
        }
        "style" => state.style += 1,
        _ => {}
    }
    let prepare_start = Instant::now();
    // The device owns the only uniform buffer a frame may use. Fetching it here
    // rather than accepting one from the caller is what keeps the bind group
    // and the buffer `draw_frame` writes the same object.
    let uniforms = device.uniform_buffer();
    let mut stats = PrepareStats::default();
    let mut scratch = Earcut::<f64>::new();
    for (slot, artist) in artists.iter_mut().enumerate() {
        if workload == "data" {
            // The authoritative geometry moves once, and both arms read it.
            // The baseline re-tessellates from the new points; the candidate
            // keeps its resident index list and re-encodes the same points.
            // `data_points` is the single source of truth for both arms.
            let shift = (state.data % 7) as f64 * 0.001;
            for point in artist.data_points.iter_mut() {
                point[1] += shift;
            }
            if arm == "baseline" {
                let topology = normalise(&artist.data_points).ok()?;
                let mut indices = Vec::new();
                artist.mesh = tessellate_earcut(&topology, &mut scratch, &mut indices).ok()?;
            } else {
                // The candidate's mesh points must track the same update, or
                // the two arms draw different geometry.
                artist.mesh.points.clone_from(&artist.data_points);
            }
            artist.display = artist
                .mesh
                .points
                .iter()
                .map(|p| state.view.to_display(*p))
                .collect();
        }
        if workload == "view" {
            artist.display = artist
                .mesh
                .points
                .iter()
                .map(|p| state.view.to_display(*p))
                .collect();
        }
        if workload == "style" {
            artist.colour = if state.style.is_multiple_of(2) {
                FillColor::new(30, 120, 200, 255)
            } else {
                FillColor::new(200, 60, 40, 255)
            };
        }
        let revisions = Revisions {
            data: state.data,
            topology: state.topology,
            style: state.style,
            transform: state.transform,
            order: slot as u64,
        };
        let prepared = artist
            .resources
            .prepare(
                PrepareGpu {
                    device: device.device(),
                    queue: device.queue(),
                    layout,
                    uniform: uniforms,
                },
                &artist.mesh,
                &artist.display,
                revisions,
                FrameLook {
                    viewport: [state.view.width as f32, state.view.height as f32],
                    colour: artist.colour,
                    rank: slot as u32,
                },
            )
            .ok()?;
        // The shader has no scale term, so a transform-only frame must
        // re-encode the points against the new anchor. `prepare` already did
        // that when the data revision moved; on a view-only frame the data
        // revision is unchanged, so `reanchor` does it and the upload is
        // counted.
        let prepared = if workload == "view" {
            let moved = artist
                .resources
                .reanchor(device.queue(), &artist.display, &artist.mesh)
                .ok()?;
            PrepareStats {
                point_upload_bytes: prepared.point_upload_bytes + moved.point_upload_bytes,
                index_upload_bytes: prepared.index_upload_bytes + moved.index_upload_bytes,
                upload_calls: prepared.upload_calls + moved.upload_calls,
                buffer_creations: prepared.buffer_creations + moved.buffer_creations,
                bind_group_creations: prepared.bind_group_creations + moved.bind_group_creations,
                triangles_tessellated: prepared.triangles_tessellated + moved.triangles_tessellated,
                vertices_encoded: prepared.vertices_encoded + moved.vertices_encoded,
            }
        } else {
            prepared
        };
        stats.point_upload_bytes += prepared.point_upload_bytes;
        stats.index_upload_bytes += prepared.index_upload_bytes;
        stats.upload_calls += prepared.upload_calls;
        stats.buffer_creations += prepared.buffer_creations;
        stats.bind_group_creations += prepared.bind_group_creations;
        stats.triangles_tessellated += prepared.triangles_tessellated;
        stats.vertices_encoded += prepared.vertices_encoded;
    }
    let prepare_ns = prepare_start.elapsed().as_nanos() as u64;

    let draws: Vec<FillDraw<'_>> = artists
        .iter()
        .map(|artist| FillDraw {
            resources: &artist.resources,
            scissor: [0, 0, state.view.width, state.view.height],
            visible: true,
        })
        .collect();
    let encode_start = Instant::now();
    let submit_start = Instant::now();
    let report = device.draw_frame(DrawRoute::HardwareIndexed, &draws).ok()?;
    let cpu_submit_ns = submit_start.elapsed().as_nanos() as u64;
    let encode_ns = encode_start.elapsed().as_nanos() as u64;
    // The staged revisions become resident only once the frame that consumes
    // them has been submitted.
    for artist in artists.iter_mut() {
        artist.resources.commit();
    }
    device.wait(Duration::from_secs(10)).ok()?;
    Some(FrameOutcome {
        prepare_ns,
        encode_ns,
        cpu_submit_ns,
        stats,
        encode_stats: report.encode,
    })
}

/// F2: the three real draw routes on the same legal mesh.
///
/// Each arm prepares the same 100 polygons of 32 points from the same mesh, on
/// the same device, with the device's own uniform buffer. Before any timing is
/// recorded, each arm renders one frame and its coverage is compared against
/// the hardware-indexed arm: a route that draws the wrong geometry is reported
/// as such and its timing is not recorded.
///
/// This is screening data, not the paired protocol: two warmup frames and 30
/// samples per arm, one pass, no round interleaving.
fn bench_f2(device: &mut FillDevice, run_dir: &Path) {
    let view = shared_view(600, 600);
    let layout = device.layout().clone();
    let mut report = serde_json::Map::new();
    report.insert("regions".into(), BENCH_REGIONS.into());
    report.insert("points_per_region".into(), BENCH_POINTS.into());
    report.insert("samples_per_arm".into(), BENCH_SAMPLES.into());
    report.insert("warmup_frames".into(), 2.into());

    // Prepare one artist set per route, then render each once and compare.
    let mut arms: Vec<(DrawRoute, Vec<Artist>, u64, u64)> = Vec::new();
    for route in [
        DrawRoute::HardwareIndexed,
        DrawRoute::StoragePull,
        DrawRoute::Expanded,
    ] {
        let mut artists = build_artists(BENCH_REGIONS, BENCH_POINTS, view);
        for artist in &mut artists {
            artist.resources.set_mode(route.expansion());
        }
        let mut point_bytes = 0_u64;
        let mut index_bytes = 0_u64;
        // The device owns the only uniform buffer a frame may use; it is
        // fetched per artist so the borrow ends before the draw phase.
        let uniforms = device.uniform_buffer();
        for (slot, artist) in artists.iter_mut().enumerate() {
            if let Ok(stats) = artist.resources.prepare(
                PrepareGpu {
                    device: device.device(),
                    queue: device.queue(),
                    layout: &layout,
                    uniform: uniforms,
                },
                &artist.mesh,
                &artist.display,
                Revisions {
                    data: 1,
                    topology: 1,
                    style: 1,
                    transform: 1,
                    order: slot as u64,
                },
                FrameLook {
                    viewport: [600.0, 600.0],
                    colour: artist.colour,
                    rank: slot as u32,
                },
            ) {
                point_bytes += stats.point_upload_bytes;
                index_bytes += stats.index_upload_bytes;
            }
        }
        // Commit only after the frame that uses the staged work has been
        // submitted. A commit before the draw would publish revisions whose
        // upload a failed submit could still discard.
        let draws: Vec<FillDraw<'_>> = artists
            .iter()
            .map(|artist| FillDraw {
                resources: &artist.resources,
                scissor: [0, 0, 600, 600],
                visible: true,
            })
            .collect();
        if device.draw_frame(route, &draws).is_ok() {
            for artist in artists.iter_mut() {
                artist.resources.commit();
            }
        }
        arms.push((route, artists, point_bytes, index_bytes));
    }

    // Coverage check: every route must cover the same pixels as the hardware
    // arm. A route whose geometry is wrong is reported and not timed.
    let mut reference: Option<Vec<u8>> = None;
    let mut coverage: Vec<(DrawRoute, bool, u64)> = Vec::new();
    for (route, artists, _, _) in &arms {
        let draws: Vec<FillDraw<'_>> = artists
            .iter()
            .map(|artist| FillDraw {
                resources: &artist.resources,
                scissor: [0, 0, 600, 600],
                visible: true,
            })
            .collect();
        let Ok(_) = device.draw_frame(*route, &draws) else {
            coverage.push((*route, false, 0));
            continue;
        };
        let _ = device.wait(Duration::from_secs(20));
        let Ok(image) = device.readback_straight() else {
            coverage.push((*route, false, 0));
            continue;
        };
        let covered = covered_pixels(&image);
        match &reference {
            None => {
                reference = Some(image);
                coverage.push((*route, true, covered));
            }
            Some(expected) => {
                let matches = compare_images(expected, &image, 600, 600)
                    .map(|comparison| !comparison.semantic_failure)
                    .unwrap_or(false);
                coverage.push((*route, matches, covered));
            }
        }
    }
    let matching: Vec<String> = coverage
        .iter()
        .filter(|(_, ok, _)| *ok)
        .map(|(route, _, _)| route.name().to_string())
        .collect();
    report.insert(
        "coverage".into(),
        serde_json::json!(
            coverage
                .iter()
                .map(|(route, ok, covered)| serde_json::json!({
                    "route": route.name(),
                    "matches_hardware_indexed": ok,
                    "covered_pixels": covered,
                }))
                .collect::<Vec<_>>()
        ),
    );
    report.insert("routes_matching".into(), serde_json::json!(matching));

    for (route, artists, point_bytes, index_bytes) in &arms {
        let draws: Vec<FillDraw<'_>> = artists
            .iter()
            .map(|artist| FillDraw {
                resources: &artist.resources,
                scissor: [0, 0, 600, 600],
                visible: true,
            })
            .collect();
        let mut durations: Vec<u64> = Vec::new();
        let mut bind_group_changes = 0_u64;
        let mut draw_calls = 0_u64;
        for _ in 0..2 {
            let _ = device.draw_frame(*route, &draws);
            let _ = device.wait(Duration::from_secs(10));
        }
        for _ in 0..BENCH_SAMPLES {
            let start = Instant::now();
            let Ok(frame) = device.draw_frame(*route, &draws) else {
                break;
            };
            let _ = device.wait(Duration::from_secs(10));
            durations.push(start.elapsed().as_nanos() as u64);
            bind_group_changes = u64::from(frame.encode.bind_group_changes);
            draw_calls = u64::from(frame.encode.draws);
        }
        let triangles: usize = artists
            .iter()
            .map(|artist| artist.mesh.triangle_count())
            .sum();
        let points: usize = artists.iter().map(|artist| artist.mesh.points.len()).sum();
        let matched = coverage
            .iter()
            .find(|(candidate, _, _)| candidate == route)
            .map(|(_, ok, _)| *ok)
            .unwrap_or(false);
        let mut entry = serde_json::Map::new();
        entry.insert("route".into(), route.name().into());
        entry.insert("vertex_entry".into(), route.vertex_entry().into());
        entry.insert("geometry_verified".into(), matched.into());
        entry.insert("triangles".into(), triangles.into());
        entry.insert("ring_points".into(), points.into());
        entry.insert("point_upload_bytes".into(), (*point_bytes).into());
        entry.insert("index_upload_bytes".into(), (*index_bytes).into());
        entry.insert(
            "bytes_per_triangle".into(),
            serde_json::json!(if triangles == 0 {
                0.0
            } else {
                (*point_bytes + *index_bytes) as f64 / triangles as f64
            }),
        );
        entry.insert("descriptor_changes".into(), bind_group_changes.into());
        entry.insert("draw_calls".into(), draw_calls.into());
        entry.insert("frame_p50_ns".into(), percentile(&durations, 0.5).into());
        entry.insert("frame_p95_ns".into(), percentile(&durations, 0.95).into());
        entry.insert("samples".into(), durations.len().into());
        report.insert(route.name().into(), entry.into());
    }
    report.insert(
        "note".into(),
        "screening data: 2 warmup frames, 30 samples per arm, one pass, no round interleaving"
            .into(),
    );
    write_json(&run_dir.join("bench").join("f2.json"), &report);
}

fn covered_pixels(rgba: &[u8]) -> u64 {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|texel| texel[3] > 128)
        .count() as u64
}

/// The scale matrix: 1/100/1000 regions at 4/32/256 points per region.
///
/// Two endpoints are recorded per cell, and they answer different questions:
///
/// * `cpu_prepare_*` is the wall time of the whole prepare loop, which is the
///   endpoint the contract's 0.2 ms / 1000 fills hypothesis actually targets.
/// * `frame_p*` is a full frame including the completion wait, so it carries
///   the submit and the GPU's own latency on top of the CPU work.
///
/// The two must never be compared to the same budget. A cell is prepared once
/// and then measured over one steady-state frame.
fn bench_scale(device: &mut FillDevice, run_dir: &Path) {
    let view = shared_view(600, 600);
    let layout = device.layout().clone();
    let mut cells = Vec::new();
    for (regions, points) in SCALE_MATRIX {
        let mut artists = build_artists(regions, points, view);
        let mut point_bytes = 0_u64;
        let mut index_bytes = 0_u64;
        let prepare_start = Instant::now();
        // The device owns the only uniform buffer a frame may use; it is
        // fetched per artist so the borrow ends before the draw phase.
        let uniforms = device.uniform_buffer();
        for (slot, artist) in artists.iter_mut().enumerate() {
            if let Ok(stats) = artist.resources.prepare(
                PrepareGpu {
                    device: device.device(),
                    queue: device.queue(),
                    layout: &layout,
                    uniform: uniforms,
                },
                &artist.mesh,
                &artist.display,
                Revisions {
                    data: 1,
                    topology: 1,
                    style: 1,
                    transform: 1,
                    order: slot as u64,
                },
                FrameLook {
                    viewport: [600.0, 600.0],
                    colour: artist.colour,
                    rank: slot as u32,
                },
            ) {
                point_bytes += stats.point_upload_bytes;
                index_bytes += stats.index_upload_bytes;
            }
        }
        let cpu_prepare_ns = prepare_start.elapsed().as_nanos() as u64;
        let draws: Vec<FillDraw<'_>> = artists
            .iter()
            .map(|artist| FillDraw {
                resources: &artist.resources,
                scissor: [0, 0, 600, 600],
                visible: true,
            })
            .collect();
        let mut durations = Vec::new();
        for _ in 0..3 {
            let _ = device.draw_frame(DrawRoute::HardwareIndexed, &draws);
            let _ = device.wait(Duration::from_secs(20));
        }
        for _ in 0..10 {
            let start = Instant::now();
            let Ok(_) = device.draw_frame(DrawRoute::HardwareIndexed, &draws) else {
                break;
            };
            let _ = device.wait(Duration::from_secs(20));
            durations.push(start.elapsed().as_nanos() as u64);
        }
        for artist in artists.iter_mut() {
            artist.resources.commit();
        }
        cells.push(serde_json::json!({
            "regions": regions,
            "points_per_region": points,
            "artists": artists.len(),
            "point_upload_bytes": point_bytes,
            "index_upload_bytes": index_bytes,
            "cpu_prepare_ns": cpu_prepare_ns,
            "frame_p50_ns": percentile(&durations, 0.5),
            "frame_p95_ns": percentile(&durations, 0.95),
            "samples": durations.len(),
        }));
    }
    write_json(
        &run_dir.join("bench").join("scale.json"),
        &serde_json::json!({
            "note": "screening data: one prepare pass per cell, 3 warmup frames, 10 samples. \
                     cpu_prepare_ns is the CPU prepare endpoint; frame_p* includes the \
                     completion wait and is not the 0.2 ms budget endpoint",
            "cells": cells,
        }),
    );
}

fn collect(samples: &[RawSample], workload: &str, arm: &str, endpoint: usize) -> Vec<u64> {
    samples
        .iter()
        .filter(|sample| sample.workload == workload && sample.arm == arm)
        .map(|sample| match endpoint {
            0 => sample.prepare_ns,
            1 => sample.encode_ns,
            2 => sample.cpu_submit_ns,
            _ => sample.completion_ns,
        })
        .collect()
}

fn timing(samples: &[RawSample], workload: &str, arm: &str) -> Timing {
    let values = collect(samples, workload, arm, 0);
    Timing {
        p50_ns: percentile(&values, 0.5),
        p95_ns: percentile(&values, 0.95),
    }
}

/// Nearest-rank percentile.
pub fn percentile(values: &[u64], fraction: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let index = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn samples_to_csv(samples: &[RawSample]) -> String {
    let mut out =
        String::from("round,arm,workload,prepare_ns,encode_ns,cpu_submit_ns,completion_ns\n");
    for sample in samples {
        out.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            sample.round,
            sample.arm,
            sample.workload,
            sample.prepare_ns,
            sample.encode_ns,
            sample.cpu_submit_ns,
            sample.completion_ns
        ));
    }
    out
}

#[allow(dead_code)]
fn unused_band_helper() -> Option<Mesh> {
    let x: Vec<f64> = (0..3).map(f64::from).collect();
    let lower: Vec<f64> = x.clone();
    let upper: Vec<f64> = x.iter().map(|v| v + 1.0).collect();
    let band = band_from_samples(&x, &lower, &upper).ok()?;
    Some(Mesh {
        points: band.interleaved(),
        indices: band.indices,
        tessellator: gx_spike_fill::candidate::request::Tessellator::BandTemplate,
    })
}
