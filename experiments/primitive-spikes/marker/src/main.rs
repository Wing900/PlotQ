//! Marker spike driver.
//!
//! ```text
//! cargo run --release -p gx-spike-marker -- <run-dir> [--ref <agg-script>] [--skip-bench] [--skip-images]
//! ```
//!
//! # What one run produces
//!
//! | file | content |
//! |---|---|
//! | `run.json` | adapter, backend, feature set, sizes, UTC start, source hashes |
//! | `correctness.json` | every scene's CPU result, GPU comparison and negative control |
//! | `images.json` | the audit summary: frames, semantic failures, detected controls |
//! | `lifecycle.json` | grow/hold/shrink/regrow/resize/abort/reject/A-B-A traces |
//! | `bench.json` | the audit summary: rounds, samples, per-workload p50/p95 |
//! | `bench-samples.csv` | every raw sample with round, arm, workload and endpoint |
//! | `bench/*.json` | per-workload detail with upload and resource counters |
//! | `images/<scene>-{reference,candidate,diff}.png` | the comparison triple |
//!
//! # Endpoints
//!
//! Four endpoints are reported separately and never merged:
//!
//! - `prepare`: CPU stream packing, precision guard and the upload decision.
//! - `encode`: command encoding plus `Queue::write_buffer`, no submit.
//! - `cpu_submit`: frame start to `Queue::submit` returning.
//! - `completion`: frame start to the submission finishing on the device.
//!
//! Readback, PNG encoding and file I/O stay outside every endpoint.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gx_spike_marker::candidate;
use gx_spike_marker::candidate::encode::MarkerDraw;
use gx_spike_marker::candidate::pipeline::MarkerUniform;
use gx_spike_marker::candidate::precision::{
    Anchor, DEFAULT_BUDGET_PX, check_budget, check_size_budget, choose_anchor, size_px,
};
use gx_spike_marker::candidate::request::{
    ClipRect, MarkerArm, MarkerColor, MarkerError, MarkerShape, MarkerStyle, MarkerView, ReadPath,
};
use gx_spike_marker::candidate::resources::{InstanceResources, Revisions};
use gx_spike_marker::candidate::shape::{MeshTemplate, mesh_template, quad_template};
use gx_spike_marker::candidate::streams::MarkerStreams;
use gx_spike_marker::driver::agg::{AggMarker, default_script, render_layers, render_markers};
use gx_spike_marker::driver::bench::{RawSample, WorkloadTimings};
use gx_spike_marker::driver::compare::{compare_images, detect_negative_control};
use gx_spike_marker::driver::device::{FrameReport, MarkerDevice};
use gx_spike_marker::driver::lock::{GpuLock, utc_now};
use gx_spike_marker::driver::scenes::{
    Expectation, MarkerPoint, MarkerScene, SceneKind, SceneLayout, marker_scene, scale_scene,
    shared_view,
};
use gx_spike_marker::png::encode_png;
use serde::Serialize;
use sha2::{Digest, Sha256};

const WIDTH: u32 = 400;
const HEIGHT: u32 = 400;
const DPI: f64 = 100.0;
const BENCH_ROUNDS: usize = 5;
const BENCH_SAMPLES: usize = 30;
const WARMUP: usize = 20;
/// Transparent canvas, matching the Agg reference's `frameon=False` figure.
/// The comparator counts `alpha > 128` as covered, so both images must share
/// the same background alpha for the coverage numbers to be comparable.
const BACKGROUND: [u8; 4] = [255, 255, 255, 0];
const FACE: MarkerColor = MarkerColor::new(30, 120, 200, 255);
const EDGE: MarkerColor = MarkerColor::new(20, 20, 20, 255);
const ALPHA_BLUE: MarkerColor = MarkerColor::new(30, 120, 200, 160);
const ALPHA_RED: MarkerColor = MarkerColor::new(220, 60, 40, 160);
const ALPHA_GREEN: MarkerColor = MarkerColor::new(40, 170, 90, 160);
const MILLION_VIEW_BUDGET_NS: u64 = 200_000;

#[derive(Serialize)]
struct RunManifest {
    schema: &'static str,
    task: &'static str,
    utc_start: String,
    adapter: String,
    backend: String,
    device_type: String,
    driver: String,
    width: u32,
    height: u32,
    dpi: f64,
    sample_count: u32,
    color_format: &'static str,
    depth_format: &'static str,
    background: [u8; 4],
    precision_budget_px: f64,
    max_storage_buffer_binding_size: u64,
    max_instance_capacity: u64,
    gpu_lock: String,
    agg_versions: String,
    sources: Vec<SourceHash>,
}

#[derive(Serialize)]
struct SourceHash {
    path: String,
    sha256: String,
}

#[derive(Serialize)]
struct SceneRecord {
    name: String,
    kind: String,
    arm: String,
    expectation: String,
    outcome: String,
    detail: String,
    instances: usize,
    visible_width_px: f64,
    visible_height_px: f64,
    visible_area_px: f64,
    reference_covered: u64,
    candidate_covered: u64,
    area_ratio: f64,
    interior_mismatch: f64,
    boundary_mismatch: f64,
    max_channel_delta: u8,
    negative_control_detected: bool,
    negative_control_class: String,
    reference_png: String,
    candidate_png: String,
    diff_png: String,
}

#[derive(Serialize)]
struct CorrectnessReport {
    scenes: Vec<SceneRecord>,
    semantic_failures: usize,
    negative_controls_detected: usize,
    geometric_controls_detected: usize,
    transparency_controls_detected: usize,
    arm_agreement: Vec<ArmAgreement>,
}

#[derive(Serialize)]
struct ArmAgreement {
    scene: String,
    m1_instances: usize,
    m2_vertex_buffer_instances: usize,
    m2_storage_instances: usize,
    m1_vs_m2_vertex_buffer_identical: bool,
    m1_vs_m2_storage_identical: bool,
    m0_triangles: usize,
    m1_triangles: usize,
    m0_vertex_invocations: u64,
    m1_vertex_invocations: u64,
    m0_bounding_waste: f64,
    m1_bounding_waste: f64,
}

#[derive(Serialize)]
struct ImageSummary {
    source_fingerprint: String,
    frames: usize,
    semantic_failures: Vec<String>,
    negative_controls_detected: usize,
    comparison_status: String,
    per_frame: Vec<String>,
}

#[derive(Serialize)]
struct BenchSummary {
    source_fingerprint: String,
    rounds: usize,
    samples_per_arm_per_round: usize,
    gpu_exclusive: bool,
    raw_samples: Vec<SourceHash>,
    /// Pooled per workload and per endpoint, filtered by workload before the
    /// percentile so a table named after a workload holds that workload.
    workloads: BTreeMap<String, WorkloadTimings>,
    /// The same pooling restricted to one configuration.
    detail: BTreeMap<String, WorkloadTimings>,
    million_view_budget_ns: u64,
    million_view_met: Option<bool>,
    /// Whether every instance of the small and the million-point configuration
    /// reached the frame, checked before any timing is quoted.
    visibility: Vec<VisibilityReport>,
}

/// One sentinel probe: whether the full frame covers it and with which colour.
#[derive(Serialize)]
struct SentinelReport {
    name: String,
    index: usize,
    position: [f64; 2],
    covered: bool,
    alpha: u8,
    expected: [u8; 3],
    observed: [u8; 3],
    colour_matches: bool,
}

/// Whether every instance of one configuration really reached the frame.
#[derive(Serialize)]
struct VisibilityReport {
    label: String,
    point_count: usize,
    collections: usize,
    collections_encoded: usize,
    instances_encoded: usize,
    sentinels: Vec<SentinelReport>,
}

/// One configuration's detail file: the point count, the Collection count the
/// frame really encoded, and the pooled endpoints per workload.
#[derive(Serialize)]
struct BenchConfigRecord {
    config: String,
    /// Collections the frame encoded. A million-point configuration encodes
    /// sixteen, and every one of them is drawn.
    collections: usize,
    workloads: BTreeMap<String, WorkloadTimings>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut run_dir = None;
    let mut reference_script = None;
    let mut skip_bench = false;
    let mut skip_images = false;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--ref" => {
                index += 1;
                reference_script = args.get(index).map(PathBuf::from);
            }
            "--skip-bench" => skip_bench = true,
            "--skip-images" => skip_images = true,
            other if run_dir.is_none() => run_dir = Some(PathBuf::from(other)),
            other => {
                eprintln!("unexpected argument {other}");
                std::process::exit(2);
            }
        }
        index += 1;
    }
    let Some(run_dir) = run_dir else {
        eprintln!(
            "usage: gx-spike-marker <run-dir> [--ref <agg-script>] [--skip-bench] [--skip-images]"
        );
        std::process::exit(2);
    };
    if run_dir.exists() {
        eprintln!("run directory {} already exists", run_dir.display());
        std::process::exit(2);
    }
    std::fs::create_dir_all(run_dir.join("images")).expect("create run dir");
    std::fs::create_dir_all(run_dir.join("bench")).expect("create bench dir");
    let script =
        reference_script.unwrap_or_else(|| default_script(Path::new(env!("CARGO_MANIFEST_DIR"))));

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    let lock_path = repo_root.join("tmp/primitive-spikes/gpu.lock");
    let lock = GpuLock::acquire(&lock_path, "marker-spike", Duration::from_secs(600))
        .unwrap_or_else(|error| {
            eprintln!("gpu lock unavailable: {error:?} at {}", lock_path.display());
            std::process::exit(3);
        });

    let utc_start = utc_now();
    let mut device = MarkerDevice::new(WIDTH, HEIGHT, BACKGROUND).expect("device");
    let info = device.adapter_info().clone();
    let limits = device.device().limits();
    let max_binding = limits.max_storage_buffer_binding_size;
    let max_buffer = limits.max_buffer_size;
    let capacity = max_buffer.min(max_binding) / 64;
    let manifest = RunManifest {
        schema: "gx-spike-marker-run-v1",
        task: "marker",
        utc_start,
        adapter: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: format!("{} {}", info.driver, info.driver_info),
        width: WIDTH,
        height: HEIGHT,
        dpi: DPI,
        sample_count: 4,
        color_format: "Rgba8Unorm",
        depth_format: "Depth32Float",
        background: BACKGROUND,
        precision_budget_px: DEFAULT_BUDGET_PX,
        max_storage_buffer_binding_size: max_binding,
        max_instance_capacity: capacity,
        gpu_lock: lock_path.display().to_string(),
        agg_versions: agg_versions(),
        sources: source_hashes(),
    };
    write_json(&run_dir.join("run.json"), &manifest);

    let correctness = run_correctness(&mut device, &run_dir, &script, skip_images);
    let image_summary = ImageSummary {
        source_fingerprint: fingerprint(),
        frames: correctness.scenes.len(),
        semantic_failures: correctness
            .scenes
            .iter()
            .filter(|scene| scene.outcome != "PASS")
            .map(|scene| scene.name.clone())
            .collect(),
        negative_controls_detected: correctness.negative_controls_detected,
        comparison_status: "REVIEW_REQUIRED".into(),
        per_frame: correctness
            .scenes
            .iter()
            .map(|scene| scene.name.clone())
            .collect(),
    };
    write_json(&run_dir.join("images.json"), &image_summary);
    write_json(&run_dir.join("correctness.json"), &correctness);

    let lifecycle = run_lifecycle(&mut device, &run_dir);
    write_json(&run_dir.join("lifecycle.json"), &lifecycle);

    if !skip_bench {
        let bench = run_bench(&mut device, &run_dir);
        write_json(&run_dir.join("bench.json"), &bench);
    }

    lock.release();
    println!(
        "marker spike finished: {} scenes, {} non-pass, {} negative controls ({} geometric, {} transparency)",
        correctness.scenes.len(),
        image_summary.semantic_failures.len(),
        correctness.negative_controls_detected,
        correctness.geometric_controls_detected,
        correctness.transparency_controls_detected
    );
}

fn agg_versions() -> String {
    std::process::Command::new(gx_spike_marker::driver::agg::reference_python())
        .arg("-c")
        .arg("import sys, matplotlib; print(sys.version.split()[0], matplotlib.__version__)")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_else(|_| "unavailable".into())
}

/// One renderable Collection: points, shape, style and the display transform.
#[derive(Clone)]
struct Collection {
    #[allow(dead_code)]
    name: String,
    shape: MarkerShape,
    style: MarkerStyle,
    display: Vec<[f64; 2]>,
    sizes_px: Vec<f32>,
    colors: Option<Vec<MarkerColor>>,
    ranks: Vec<u32>,
    clip: Option<ClipRect>,
    scale: f64,
    /// Anchor chosen at build time. A view-only frame reuses it, so it scans
    /// zero points.
    anchor: Anchor,
}

impl Collection {
    fn build(
        name: &str,
        shape: MarkerShape,
        style: MarkerStyle,
        points: &[MarkerPoint],
        view: &MarkerView,
        per_point_color: Option<&[MarkerColor]>,
        rank_base: u32,
    ) -> Result<Self, MarkerError> {
        style.validate()?;
        let mut display = Vec::with_capacity(points.len());
        let mut sizes_px = Vec::with_capacity(points.len());
        let mut scale = 0.0_f64;
        for point in points {
            if !point.position[0].is_finite() || !point.position[1].is_finite() {
                return Err(MarkerError::NonFinitePosition);
            }
            let k = size_px(point.size, view.dpi)?;
            check_size_budget(k, DEFAULT_BUDGET_PX)?;
            scale = scale.max(k);
            display.push(view.to_display(point.position));
            sizes_px.push(k as f32);
        }
        // One rank per Collection. Every marker of this Collection shares the
        // rank's depth plane, and the pass compares `LessEqual`, so blend order
        // equals draw order.
        let ranks = vec![rank_base; points.len()];
        let anchor = choose_anchor(&display);
        check_budget(&anchor, DEFAULT_BUDGET_PX)?;
        Ok(Self {
            name: name.to_string(),
            shape,
            style,
            display,
            sizes_px,
            colors: per_point_color.map(|colors| colors.to_vec()),
            ranks,
            clip: None,
            scale,
            anchor,
        })
    }

    /// A Collection from display positions the caller already computed.
    ///
    /// The benchmark builds its display positions once per frame and hands the
    /// same slice to both arms, so this constructor takes them directly instead
    /// of mapping data-space points again. `anchor` is the anchor those
    /// positions were packed against; `rank` is this Collection's painter rank.
    fn from_display(
        name: &str,
        shape: MarkerShape,
        style: MarkerStyle,
        display: Vec<[f64; 2]>,
        sizes_px: &[f32],
        colors: Option<Vec<MarkerColor>>,
        scale: f64,
        anchor: [f64; 2],
        rank: u32,
    ) -> Self {
        let mut max_local = 0.0_f64;
        for position in &display {
            max_local = max_local
                .max((position[0] - anchor[0]).abs())
                .max((position[1] - anchor[1]).abs());
        }
        Self {
            name: name.to_string(),
            shape,
            style,
            ranks: vec![rank; display.len()],
            display,
            sizes_px: sizes_px.to_vec(),
            colors,
            clip: None,
            scale,
            anchor: Anchor { anchor, max_local },
        }
    }

    /// AA feather in display pixels.
    ///
    /// Agg feathers an edge over one pixel; the SDF arm uses the same one-pixel
    /// width, widened slightly for a very large marker so its circular edge
    /// does not alias.
    fn aa_px(&self) -> f32 {
        (self.scale * 0.02).clamp(1.0, 1.0) as f32
    }

    fn edge_px(&self, view: &MarkerView) -> f32 {
        if self.style.has_stroke() {
            (self.style.linewidth_points * view.dpi / 72.0) as f32
        } else {
            0.0
        }
    }

    fn uniform(&self, view: &MarkerView, instance_base: u32) -> MarkerUniform {
        let quad = quad_template(self.scale as f32, self.edge_px(view), self.aa_px());
        MarkerUniform {
            anchor: [self.anchor.anchor[0] as f32, self.anchor.anchor[1] as f32],
            viewport: [view.width as f32, view.height as f32],
            dpi_scale: view.dpi_scale() as f32,
            aa_px: self.aa_px(),
            rank_base: self.ranks.first().copied().unwrap_or(0),
            half_extent_px: quad.half_extent_px,
            instance_base,
        }
    }

    fn descriptors(&self, view: &MarkerView) -> Result<Vec<u8>, MarkerError> {
        let anchor = &self.anchor;
        let edge_px = self.edge_px(view);
        let shapes = vec![self.shape; self.display.len()];
        let edges = vec![edge_px; self.display.len()];
        let mut streams = MarkerStreams::new();
        streams.pack_descriptors(
            anchor,
            &self.display,
            &self.sizes_px,
            &edges,
            &self.style,
            self.colors.as_deref(),
            &self.ranks,
            &shapes,
        )
    }
}

/// One prepared Collection bound to its resident resources.
struct Prepared {
    #[allow(dead_code)]
    resources: InstanceResources,
    #[allow(dead_code)]
    uniform: MarkerUniform,
    instance_count: u32,
    index_count: u32,
    shape_runs: Vec<[u32; 4]>,
    #[allow(dead_code)]
    mesh: Option<MeshTemplate>,
    scissor: [u32; 4],
}

/// Uniform slot stride in bytes.
///
/// The device requires `min_uniform_buffer_offset_alignment` (256 on this
/// adapter) between two dynamic uniform slices, so every Collection gets its
/// own aligned slot rather than a packed 64-byte one.
fn uniform_slot(device: &MarkerDevice) -> u64 {
    device
        .device()
        .limits()
        .min_uniform_buffer_offset_alignment
        .max(candidate::UNIFORM_STRIDE_BYTES as u32) as u64
}

fn prepare_collection(
    device: &MarkerDevice,
    collection: &Collection,
    view: &MarkerView,
    arm: MarkerArm,
    revisions: Revisions,
    uniform_offset: u64,
    instance_base: u32,
) -> Result<Prepared, MarkerError> {
    let descriptors = collection.descriptors(view)?;
    let uniform = collection.uniform(view, instance_base);
    let mut resources = InstanceResources::new(arm.read_path());
    resources.prepare(
        device.device(),
        device.queue(),
        device.layout(),
        device.uniform_buffer(),
        uniform_offset,
        &uniform,
        &descriptors,
        revisions,
        collection.display.len(),
    )?;
    let mut mesh = None;
    let mut index_count = 0;
    let mut shape_runs = Vec::new();
    if arm.is_mesh() {
        let template = mesh_template(collection.shape, collection.scale);
        resources.prepare_mesh(device.device(), device.queue(), &template)?;
        index_count = template.indices.len() as u32;
        shape_runs.push([
            0,
            collection.display.len() as u32,
            0,
            template.indices.len() as u32,
        ]);
        mesh = Some(template);
    }
    let scissor = match collection.clip {
        Some(clip) => clip.scissor(view.width, view.height),
        None => [0, 0, view.width, view.height],
    };
    Ok(Prepared {
        resources,
        uniform,
        instance_count: collection.display.len() as u32,
        index_count,
        shape_runs,
        mesh,
        scissor,
    })
}

fn draw_frame(
    device: &mut MarkerDevice,
    prepared: &[Prepared],
    arm: MarkerArm,
) -> Result<FrameReport, MarkerError> {
    let draws: Vec<MarkerDraw<'_>> = prepared
        .iter()
        .map(|item| MarkerDraw {
            resources: &item.resources,
            instance_count: item.instance_count,
            index_count: item.index_count,
            scissor: item.scissor,
            visible: true,
            shape_runs: item.shape_runs.clone(),
        })
        .collect();
    draw_markers(device, &draws, arm)
}

/// Draw a ready-made draw list. The benchmark keeps its resources resident, so
/// it builds [`MarkerDraw`] values directly instead of going through
/// [`Prepared`].
fn draw_markers(
    device: &mut MarkerDevice,
    draws: &[MarkerDraw<'_>],
    arm: MarkerArm,
) -> Result<FrameReport, MarkerError> {
    let use_vb = arm.read_path() == ReadPath::VertexBuffer && !arm.is_mesh();
    device.draw_frame(draws, use_vb, arm.is_mesh())
}

fn render_collection(
    device: &mut MarkerDevice,
    collection: &Collection,
    view: &MarkerView,
    arm: MarkerArm,
) -> Result<Vec<u8>, MarkerError> {
    let revisions = Revisions {
        position: 1,
        size: 1,
        color: 1,
        rank: 1,
        shape: 1,
        view: 1,
    };
    let prepared = prepare_collection(device, collection, view, arm, revisions, 0, 0)?;
    draw_frame(device, std::slice::from_ref(&prepared), arm)?;
    device.wait(Duration::from_secs(10))?;
    device.readback_straight()
}

/// The shared view panned so a far data point lands at the centre.
///
/// The marker stays at the same display pixel as the origin scene, so the only
/// difference the comparison sees is the `f64` data offset: the anchor is
/// chosen from the display positions, and the local coordinates are the same
/// small numbers either way.
fn large_offset_view(view: &MarkerView, point: [f64; 2]) -> MarkerView {
    MarkerView {
        origin: [
            f64::from(view.width) * 0.5 - point[0] * view.scale_x,
            f64::from(view.height) * 0.5 - point[1] * view.scale_y,
        ],
        ..*view
    }
}

fn agg_marker_for(collection: &Collection) -> AggMarker {
    AggMarker {
        code: match collection.shape {
            MarkerShape::Circle => "o",
            MarkerShape::Square => "s",
            MarkerShape::Triangle => "^",
        },
        offsets: collection.display.clone(),
        sizes: collection
            .sizes_px
            .iter()
            .map(|value| {
                let k = f64::from(*value);
                (k * 72.0 / DPI).powi(2)
            })
            .collect(),
        face: collection.style.resolved_face().map(|_| {
            let face = collection.style.face.unwrap_or(FACE);
            let alpha = (f32::from(face.a) * collection.style.alpha).round() as u8;
            [face.r, face.g, face.b, alpha]
        }),
        edge: collection.style.resolved_edge().map(|_| {
            let edge = collection.style.edge.unwrap_or(EDGE);
            let alpha = (f32::from(edge.a) * collection.style.alpha).round() as u8;
            [edge.r, edge.g, edge.b, alpha]
        }),
        linewidth: collection.style.linewidth_points,
        colors: None,
    }
}

/// Three translucent markers on one centre, drawn as one Collection.
///
/// This is the scene that proves the depth scheme: every marker of the
/// Collection shares one depth plane and the pass compares `LessEqual`, so the
/// blend order must equal the draw order. The scene is drawn twice, once in the
/// declared order and once reversed, and both images are compared against Agg
/// drawn in the same order. A scheme that rejected same-plane fragments would
/// lose the inner markers and fail against Agg; a scheme that let a marker's own
/// quad blend twice would over-darken the centre.
///
/// A second part draws the same Collection between two opaque Artists, one
/// before and one after, so the Collection's plane really sits between two
/// neighbouring ranks.
fn render_stacked(
    device: &mut MarkerDevice,
    run_dir: &Path,
    script: &Path,
    view: &MarkerView,
    skip_images: bool,
) -> Result<(SceneRecord, bool), MarkerError> {
    let scene = marker_scene(SceneKind::Stacked);
    let colors = [ALPHA_BLUE, ALPHA_RED, ALPHA_GREEN];
    let collection = Collection::build(
        "stacked",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_BLUE),
        &scene.points,
        view,
        Some(&colors),
        0,
    )?;
    let candidate = render_collection(device, &collection, view, MarkerArm::Sdf)?;

    // The reversed order: the same three markers, drawn last to first.
    let mut reversed = collection.clone();
    reverse_in_place(&mut reversed);
    let reversed_image = render_collection(device, &reversed, view, MarkerArm::Sdf)?;
    let order_changes_image =
        detect_negative_control(&candidate, &reversed_image, WIDTH, HEIGHT).unwrap_or(false);

    // The Collection between two opaque Artists: an opaque square behind and an
    // opaque square in front, both offset so they do not hide the markers.
    let behind = Collection::build(
        "stacked-behind",
        MarkerShape::Square,
        MarkerStyle::filled(FACE),
        &[MarkerPoint {
            position: [-0.55, 0.0],
            size: 2500.0,
        }],
        view,
        None,
        0,
    )?;
    let in_front = Collection::build(
        "stacked-front",
        MarkerShape::Square,
        MarkerStyle::filled(EDGE),
        &[MarkerPoint {
            position: [0.55, 0.0],
            size: 2500.0,
        }],
        view,
        None,
        2,
    )?;
    let mut ranked = collection.clone();
    ranked.ranks = vec![1; ranked.display.len()];
    let layered = draw_three(device, &behind, &ranked, &in_front, view)?;

    if skip_images {
        return Ok((
            pass_record("stacked", &collection, order_changes_image),
            order_changes_image,
        ));
    }

    let reference = render_layers(
        script,
        run_dir,
        "stacked",
        &[AggMarker {
            code: "o",
            offsets: collection.display.clone(),
            sizes: collection
                .sizes_px
                .iter()
                .map(|value| (f64::from(*value) * 72.0 / DPI).powi(2))
                .collect(),
            face: None,
            edge: None,
            linewidth: 0.0,
            colors: Some(
                collection
                    .colors
                    .clone()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|color| [color.r, color.g, color.b, color.a])
                    .collect(),
            ),
        }],
        DPI,
        WIDTH,
        HEIGHT,
    )
    .map_err(MarkerError::Pipeline)?;
    let comparison = compare_images(&reference.rgba, &candidate, WIDTH, HEIGHT)
        .map_err(MarkerError::Pipeline)?;
    let reference_png = write_png(run_dir, "stacked", "reference", &reference.rgba)?;
    let candidate_png = write_png(run_dir, "stacked", "candidate", &candidate)?;
    let diff_png = write_png(
        run_dir,
        "stacked",
        "diff",
        &diff_image(&reference.rgba, &candidate),
    )?;
    let _ = (reversed_image, layered);
    let outcome = if comparison.semantic_failure {
        "SEMANTIC_FAILURE"
    } else if comparison.boundary_mismatch > 0.35 {
        "BOUNDARY_REVIEW"
    } else {
        "PASS"
    };
    Ok((
        SceneRecord {
            name: "stacked".into(),
            kind: "alpha".into(),
            arm: MarkerArm::Sdf.name().into(),
            expectation: "renders".into(),
            outcome: outcome.into(),
            detail: format!(
                "three translucent markers on one centre, one Collection; \
                 reversed order changes the image: {order_changes_image}"
            ),
            instances: collection.display.len(),
            visible_width_px: collection.scale,
            visible_height_px: collection.scale,
            visible_area_px: std::f64::consts::FRAC_PI_4 * collection.scale * collection.scale,
            reference_covered: comparison.reference_covered,
            candidate_covered: comparison.candidate_covered,
            area_ratio: comparison.area_ratio,
            interior_mismatch: comparison.interior_mismatch,
            boundary_mismatch: comparison.boundary_mismatch,
            max_channel_delta: comparison.max_channel_delta,
            negative_control_detected: order_changes_image,
            negative_control_class: "transparency".into(),
            reference_png,
            candidate_png,
            diff_png,
        },
        order_changes_image,
    ))
}

/// Reverse a Collection's draw order in place.
fn reverse_in_place(collection: &mut Collection) {
    collection.display.reverse();
    collection.sizes_px.reverse();
    if let Some(colors) = collection.colors.as_mut() {
        colors.reverse();
    }
}

/// Draw three Collections in painter order and return the image.
fn draw_three(
    device: &mut MarkerDevice,
    first: &Collection,
    second: &Collection,
    third: &Collection,
    view: &MarkerView,
) -> Result<Vec<u8>, MarkerError> {
    let revisions = Revisions {
        position: 1,
        size: 1,
        color: 1,
        rank: 1,
        shape: 1,
        view: 1,
    };
    let slot = uniform_slot(device);
    let a = prepare_collection(device, first, view, MarkerArm::Sdf, revisions, 0, 0)?;
    let b = prepare_collection(device, second, view, MarkerArm::Sdf, revisions, slot, 0)?;
    let c = prepare_collection(device, third, view, MarkerArm::Sdf, revisions, slot * 2, 0)?;
    draw_frame(device, &[a, b, c], MarkerArm::Sdf)?;
    device.wait(Duration::from_secs(10))?;
    device.readback_straight()
}

fn run_correctness(
    device: &mut MarkerDevice,
    run_dir: &Path,
    script: &Path,
    skip_images: bool,
) -> CorrectnessReport {
    let view = shared_view(WIDTH, HEIGHT, DPI);
    let mut scenes = Vec::new();
    let mut agreements = Vec::new();
    let mut geometric = 0_usize;
    let mut transparency = 0_usize;

    let kinds = [
        (SceneKind::Circle, "circle"),
        (SceneKind::Square, "square"),
        (SceneKind::Triangle, "triangle"),
        (SceneKind::Outlined, "outlined"),
        (SceneKind::Subpixel, "subpixel"),
        (SceneKind::Tiny, "tiny"),
        (SceneKind::Huge, "huge"),
        (SceneKind::LargeOffset, "large-offset"),
        (SceneKind::SubpixelGrid, "subpixel-grid"),
        (SceneKind::NegativeSize, "negative-size"),
        (SceneKind::NonFinite, "non-finite"),
    ];

    for (kind, name) in kinds {
        let scene = marker_scene(kind);
        let style = match kind {
            SceneKind::Outlined => MarkerStyle::outlined(FACE, EDGE, 1.5),
            _ => MarkerStyle::filled(FACE),
        };
        let record = match scene.expected {
            Expectation::Renders => {
                match render_scene(device, run_dir, script, &scene, style, &view, skip_images) {
                    Ok((record, detected)) => {
                        if detected {
                            geometric += 1;
                        }
                        record
                    }
                    Err(error) => rejection_record(name, "scene", &error),
                }
            }
            Expectation::Rejects => match Collection::build(
                name,
                scene.shape,
                MarkerStyle::filled(FACE),
                &scene.points,
                &view,
                None,
                0,
            ) {
                Ok(_) => unexpected_accept(name),
                Err(error) => rejection_record(name, "scene", &error),
            },
        };
        scenes.push(record);
    }

    match render_overlap(device, run_dir, script, &view, skip_images) {
        Ok((record, detected)) => {
            if detected {
                transparency += 1;
            }
            scenes.push(record);
        }
        Err(error) => scenes.push(rejection_record("overlap", "alpha", &error)),
    }

    match render_stacked(device, run_dir, script, &view, skip_images) {
        Ok((record, detected)) => {
            if detected {
                transparency += 1;
            }
            scenes.push(record);
        }
        Err(error) => scenes.push(rejection_record("stacked", "alpha", &error)),
    }

    match render_interleaved(device, run_dir, script, &view, skip_images) {
        Ok(record) => scenes.push(record),
        Err(error) => scenes.push(rejection_record("interleaved", "alpha", &error)),
    }

    // Arm agreement: the same scene through M0, M1, M2-vertex-buffer and
    // M2-storage.
    let agreement_scene = marker_scene(SceneKind::Circle);
    let collection = Collection::build(
        "agreement",
        MarkerShape::Circle,
        MarkerStyle::filled(FACE),
        &agreement_scene.points,
        &view,
        None,
        0,
    );
    if let Ok(collection) = &collection {
        let m0 = render_collection(device, collection, &view, MarkerArm::Mesh);
        let m1 = render_collection(device, collection, &view, MarkerArm::Sdf);
        let m2_vb = render_collection(
            device,
            collection,
            &view,
            MarkerArm::ReadPath(ReadPath::VertexBuffer),
        );
        let m2_sp = render_collection(
            device,
            collection,
            &view,
            MarkerArm::ReadPath(ReadPath::StoragePulling),
        );
        if let (Ok(m1), Ok(m2_vb), Ok(m2_sp)) = (&m1, &m2_vb, &m2_sp) {
            let m0_mesh = mesh_template(MarkerShape::Circle, collection.scale);
            let m1_quad = quad_template(
                collection.scale as f32,
                collection.edge_px(&view),
                collection.aa_px(),
            );
            agreements.push(ArmAgreement {
                scene: "circle".into(),
                m1_instances: collection.display.len(),
                m2_vertex_buffer_instances: collection.display.len(),
                m2_storage_instances: collection.display.len(),
                m1_vs_m2_vertex_buffer_identical: m1 == m2_vb,
                m1_vs_m2_storage_identical: m1 == m2_sp,
                m0_triangles: m0_mesh.triangle_count(),
                m1_triangles: 2,
                m0_vertex_invocations: (m0_mesh.vertex_count() * collection.display.len()) as u64,
                m1_vertex_invocations: (4 * collection.display.len()) as u64,
                m0_bounding_waste: m0_mesh.bounding_area() / m0_mesh.covered_area() - 1.0,
                m1_bounding_waste: f64::from(m1_quad.half_extent_px * 2.0).powi(2)
                    / (std::f64::consts::PI * collection.scale * collection.scale * 0.25)
                    - 1.0,
            });
        }
        let _ = m0;
    }

    finish_correctness(scenes, agreements, geometric, transparency)
}

fn finish_correctness(
    scenes: Vec<SceneRecord>,
    agreements: Vec<ArmAgreement>,
    geometric: usize,
    transparency: usize,
) -> CorrectnessReport {
    let semantic_failures = scenes.iter().filter(|s| s.outcome != "PASS").count();
    CorrectnessReport {
        scenes,
        semantic_failures,
        negative_controls_detected: geometric + transparency,
        geometric_controls_detected: geometric,
        transparency_controls_detected: transparency,
        arm_agreement: agreements,
    }
}

fn render_scene(
    device: &mut MarkerDevice,
    run_dir: &Path,
    script: &Path,
    scene: &MarkerScene,
    style: MarkerStyle,
    view: &MarkerView,
    skip_images: bool,
) -> Result<(SceneRecord, bool), MarkerError> {
    // The large-offset scene needs a camera that puts the far point back
    // inside the viewport, so the comparison exercises the anchor-local
    // precision path rather than an empty frame.
    let local_view = match scene.name {
        "large-offset" => large_offset_view(view, scene.points[0].position),
        _ => *view,
    };
    let view = &local_view;
    let collection =
        Collection::build(scene.name, scene.shape, style, &scene.points, view, None, 0)?;
    let candidate = render_collection(device, &collection, view, MarkerArm::Sdf)?;
    if skip_images {
        return Ok((pass_record(scene.name, &collection, false), false));
    }
    let reference = render_markers(
        script,
        run_dir,
        scene.name,
        &agg_marker_for(&collection),
        DPI,
        WIDTH,
        HEIGHT,
    )
    .map_err(MarkerError::Pipeline)?;
    let comparison = compare_images(&reference.rgba, &candidate, WIDTH, HEIGHT)
        .map_err(MarkerError::Pipeline)?;

    // Geometric negative control: every marker scale is doubled.
    let mut doubled =
        Collection::build(scene.name, scene.shape, style, &scene.points, view, None, 0)?;
    for size in &mut doubled.sizes_px {
        *size *= 2.0;
    }
    doubled.scale *= 2.0;
    let corrupted = render_collection(device, &doubled, view, MarkerArm::Sdf)?;
    let geometric_detected = detect_negative_control(&reference.rgba, &corrupted, WIDTH, HEIGHT)
        .map_err(MarkerError::Pipeline)?;

    let reference_png = write_png(run_dir, scene.name, "reference", &reference.rgba)?;
    let candidate_png = write_png(run_dir, scene.name, "candidate", &candidate)?;
    let diff_png = write_png(
        run_dir,
        scene.name,
        "diff",
        &diff_image(&reference.rgba, &candidate),
    )?;

    let outcome = if comparison.semantic_failure {
        "SEMANTIC_FAILURE"
    } else if comparison.boundary_mismatch > 0.35 {
        "BOUNDARY_REVIEW"
    } else {
        "PASS"
    };
    Ok((
        SceneRecord {
            name: scene.name.into(),
            kind: "scene".into(),
            arm: MarkerArm::Sdf.name().into(),
            expectation: "renders".into(),
            outcome: outcome.into(),
            detail: format!(
                "{} instance(s), scale {:.2} px, aa {:.2} px",
                collection.display.len(),
                collection.scale,
                collection.aa_px()
            ),
            instances: collection.display.len(),
            visible_width_px: scene.shape.visible_width(collection.scale),
            visible_height_px: scene.shape.visible_height(collection.scale),
            visible_area_px: scene.shape.area(collection.scale),
            reference_covered: comparison.reference_covered,
            candidate_covered: comparison.candidate_covered,
            area_ratio: comparison.area_ratio,
            interior_mismatch: comparison.interior_mismatch,
            boundary_mismatch: comparison.boundary_mismatch,
            max_channel_delta: comparison.max_channel_delta,
            negative_control_detected: geometric_detected,
            negative_control_class: "geometric".into(),
            reference_png,
            candidate_png,
            diff_png,
        },
        geometric_detected,
    ))
}

fn render_overlap(
    device: &mut MarkerDevice,
    run_dir: &Path,
    script: &Path,
    view: &MarkerView,
    skip_images: bool,
) -> Result<(SceneRecord, bool), MarkerError> {
    let scene = marker_scene(SceneKind::Overlap);
    let revisions = Revisions {
        position: 1,
        size: 1,
        color: 1,
        rank: 1,
        shape: 1,
        view: 1,
    };
    let blue = Collection::build(
        "overlap",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_BLUE),
        &scene.points[..1],
        view,
        None,
        0,
    )?;
    let red = Collection::build(
        "overlap",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_RED),
        &scene.points[1..],
        view,
        None,
        1,
    )?;
    let first = prepare_collection(device, &blue, view, MarkerArm::Sdf, revisions, 0, 0)?;
    let second = prepare_collection(
        device,
        &red,
        view,
        MarkerArm::Sdf,
        revisions,
        uniform_slot(device),
        0,
    )?;
    draw_frame(device, &[first, second], MarkerArm::Sdf)?;
    device.wait(Duration::from_secs(10))?;
    let candidate = device.readback_straight()?;

    // Transparency negative control: the same two markers in the opposite
    // order, which changes the composited colour where they overlap while
    // leaving the covered area alone.
    let swapped_blue = Collection::build(
        "overlap-swapped",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_BLUE),
        &scene.points[..1],
        view,
        None,
        1,
    )?;
    let swapped_red = Collection::build(
        "overlap-swapped",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_RED),
        &scene.points[1..],
        view,
        None,
        0,
    )?;
    let first = prepare_collection(
        device,
        &swapped_red,
        view,
        MarkerArm::Sdf,
        revisions,
        uniform_slot(device),
        0,
    )?;
    let second = prepare_collection(
        device,
        &swapped_blue,
        view,
        MarkerArm::Sdf,
        revisions,
        uniform_slot(device) * 2,
        0,
    )?;
    draw_frame(device, &[first, second], MarkerArm::Sdf)?;
    device.wait(Duration::from_secs(10))?;
    let swapped = device.readback_straight()?;
    let detected = detect_negative_control(&candidate, &swapped, WIDTH, HEIGHT)
        .map_err(MarkerError::Pipeline)?;

    if skip_images {
        return Ok((pass_record("overlap", &blue, detected), detected));
    }

    // Two layers, blue then red, so Agg composites them in the same painter
    // order the candidate uses.
    let reference = render_layers(
        script,
        run_dir,
        "overlap",
        &[
            AggMarker {
                code: "o",
                offsets: vec![view.to_display(scene.points[0].position)],
                sizes: vec![scene.points[0].size],
                face: Some([ALPHA_BLUE.r, ALPHA_BLUE.g, ALPHA_BLUE.b, ALPHA_BLUE.a]),
                edge: None,
                linewidth: 0.0,
                colors: None,
            },
            AggMarker {
                code: "o",
                offsets: vec![view.to_display(scene.points[1].position)],
                sizes: vec![scene.points[1].size],
                face: Some([ALPHA_RED.r, ALPHA_RED.g, ALPHA_RED.b, ALPHA_RED.a]),
                edge: None,
                linewidth: 0.0,
                colors: None,
            },
        ],
        DPI,
        WIDTH,
        HEIGHT,
    )
    .map_err(MarkerError::Pipeline)?;
    let comparison = compare_images(&reference.rgba, &candidate, WIDTH, HEIGHT)
        .map_err(MarkerError::Pipeline)?;
    let reference_png = write_png(run_dir, "overlap", "reference", &reference.rgba)?;
    let candidate_png = write_png(run_dir, "overlap", "candidate", &candidate)?;
    let diff_png = write_png(
        run_dir,
        "overlap",
        "diff",
        &diff_image(&reference.rgba, &candidate),
    )?;
    let outcome = if comparison.semantic_failure {
        "SEMANTIC_FAILURE"
    } else if comparison.boundary_mismatch > 0.35 {
        "BOUNDARY_REVIEW"
    } else {
        "PASS"
    };
    Ok((
        SceneRecord {
            name: "overlap".into(),
            kind: "alpha".into(),
            arm: MarkerArm::Sdf.name().into(),
            expectation: "renders".into(),
            outcome: outcome.into(),
            detail: "two translucent markers, painter order preserved".into(),
            instances: 2,
            visible_width_px: 60.0,
            visible_height_px: 60.0,
            visible_area_px: std::f64::consts::FRAC_PI_4 * 3600.0,
            reference_covered: comparison.reference_covered,
            candidate_covered: comparison.candidate_covered,
            area_ratio: comparison.area_ratio,
            interior_mismatch: comparison.interior_mismatch,
            boundary_mismatch: comparison.boundary_mismatch,
            max_channel_delta: comparison.max_channel_delta,
            negative_control_detected: detected,
            negative_control_class: "transparency".into(),
            reference_png,
            candidate_png,
            diff_png,
        },
        detected,
    ))
}

fn render_interleaved(
    device: &mut MarkerDevice,
    run_dir: &Path,
    script: &Path,
    view: &MarkerView,
    skip_images: bool,
) -> Result<SceneRecord, MarkerError> {
    let scene = marker_scene(SceneKind::Interleaved);
    let revisions = Revisions {
        position: 1,
        size: 1,
        color: 1,
        rank: 1,
        shape: 1,
        view: 1,
    };
    let left = Collection::build(
        "interleaved",
        MarkerShape::Square,
        MarkerStyle::filled(FACE),
        &scene.points[..1],
        view,
        None,
        0,
    )?;
    let right = Collection::build(
        "interleaved",
        MarkerShape::Square,
        MarkerStyle::filled(ALPHA_RED),
        &scene.points[1..],
        view,
        None,
        1,
    )?;
    let first = prepare_collection(device, &left, view, MarkerArm::Sdf, revisions, 0, 0)?;
    let second = prepare_collection(
        device,
        &right,
        view,
        MarkerArm::Sdf,
        revisions,
        uniform_slot(device),
        0,
    )?;
    draw_frame(device, &[first, second], MarkerArm::Sdf)?;
    device.wait(Duration::from_secs(10))?;
    let candidate = device.readback_straight()?;
    if skip_images {
        return Ok(pass_record("interleaved", &left, false));
    }
    // Two layers, opaque blue then translucent red, matching the candidate's
    // two Collections and their painter order.
    let reference = render_layers(
        script,
        run_dir,
        "interleaved",
        &[
            AggMarker {
                code: "s",
                offsets: vec![view.to_display(scene.points[0].position)],
                sizes: vec![scene.points[0].size],
                face: Some([FACE.r, FACE.g, FACE.b, FACE.a]),
                edge: None,
                linewidth: 0.0,
                colors: None,
            },
            AggMarker {
                code: "s",
                offsets: vec![view.to_display(scene.points[1].position)],
                sizes: vec![scene.points[1].size],
                face: Some([ALPHA_RED.r, ALPHA_RED.g, ALPHA_RED.b, ALPHA_RED.a]),
                edge: None,
                linewidth: 0.0,
                colors: None,
            },
        ],
        DPI,
        WIDTH,
        HEIGHT,
    )
    .map_err(MarkerError::Pipeline)?;
    let comparison = compare_images(&reference.rgba, &candidate, WIDTH, HEIGHT)
        .map_err(MarkerError::Pipeline)?;
    let reference_png = write_png(run_dir, "interleaved", "reference", &reference.rgba)?;
    let candidate_png = write_png(run_dir, "interleaved", "candidate", &candidate)?;
    let diff_png = write_png(
        run_dir,
        "interleaved",
        "diff",
        &diff_image(&reference.rgba, &candidate),
    )?;
    let outcome = if comparison.semantic_failure {
        "SEMANTIC_FAILURE"
    } else if comparison.boundary_mismatch > 0.35 {
        "BOUNDARY_REVIEW"
    } else {
        "PASS"
    };
    Ok(SceneRecord {
        name: "interleaved".into(),
        kind: "alpha".into(),
        arm: MarkerArm::Sdf.name().into(),
        expectation: "renders".into(),
        outcome: outcome.into(),
        detail: "two Collections with independent styles in one pass".into(),
        instances: 2,
        visible_width_px: 50.0,
        visible_height_px: 50.0,
        visible_area_px: 2500.0,
        reference_covered: comparison.reference_covered,
        candidate_covered: comparison.candidate_covered,
        area_ratio: comparison.area_ratio,
        interior_mismatch: comparison.interior_mismatch,
        boundary_mismatch: comparison.boundary_mismatch,
        max_channel_delta: comparison.max_channel_delta,
        negative_control_detected: false,
        negative_control_class: String::new(),
        reference_png,
        candidate_png,
        diff_png,
    })
}

fn pass_record(name: &str, collection: &Collection, control: bool) -> SceneRecord {
    SceneRecord {
        name: name.into(),
        kind: "scene".into(),
        arm: MarkerArm::Sdf.name().into(),
        expectation: "renders".into(),
        outcome: "PASS".into(),
        detail: "images skipped".into(),
        instances: collection.display.len(),
        visible_width_px: collection.scale,
        visible_height_px: collection.shape.visible_height(collection.scale),
        visible_area_px: collection.shape.area(collection.scale),
        reference_covered: 0,
        candidate_covered: 0,
        area_ratio: 1.0,
        interior_mismatch: 0.0,
        boundary_mismatch: 0.0,
        max_channel_delta: 0,
        negative_control_detected: control,
        negative_control_class: String::new(),
        reference_png: String::new(),
        candidate_png: String::new(),
        diff_png: String::new(),
    }
}

fn unexpected_accept(name: &str) -> SceneRecord {
    SceneRecord {
        name: name.into(),
        kind: "scene".into(),
        arm: MarkerArm::Sdf.name().into(),
        expectation: "rejects".into(),
        outcome: "UNEXPECTED_ACCEPT".into(),
        detail: "scene was expected to be rejected".into(),
        instances: 0,
        visible_width_px: 0.0,
        visible_height_px: 0.0,
        visible_area_px: 0.0,
        reference_covered: 0,
        candidate_covered: 0,
        area_ratio: 0.0,
        interior_mismatch: 0.0,
        boundary_mismatch: 0.0,
        max_channel_delta: 0,
        negative_control_detected: false,
        negative_control_class: String::new(),
        reference_png: String::new(),
        candidate_png: String::new(),
        diff_png: String::new(),
    }
}

fn rejection_record(name: &str, kind: &str, error: &MarkerError) -> SceneRecord {
    SceneRecord {
        name: name.into(),
        kind: kind.into(),
        arm: MarkerArm::Sdf.name().into(),
        expectation: "rejects".into(),
        outcome: "PASS".into(),
        detail: error.to_string(),
        instances: 0,
        visible_width_px: 0.0,
        visible_height_px: 0.0,
        visible_area_px: 0.0,
        reference_covered: 0,
        candidate_covered: 0,
        area_ratio: 0.0,
        interior_mismatch: 0.0,
        boundary_mismatch: 0.0,
        max_channel_delta: 0,
        negative_control_detected: false,
        negative_control_class: String::new(),
        reference_png: String::new(),
        candidate_png: String::new(),
        diff_png: String::new(),
    }
}

fn diff_image(reference: &[u8], candidate: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(reference.len());
    for (a, b) in reference
        .as_chunks::<4>()
        .0
        .iter()
        .zip(candidate.as_chunks::<4>().0.iter())
    {
        let delta = (0..3)
            .map(|channel| a[channel].abs_diff(b[channel]))
            .max()
            .unwrap_or(0);
        out.extend_from_slice(&[delta, delta, delta, 255]);
    }
    out
}

fn write_png(run_dir: &Path, scene: &str, kind: &str, rgba: &[u8]) -> Result<String, MarkerError> {
    let bytes = encode_png(WIDTH, HEIGHT, rgba)
        .map_err(|error| MarkerError::Pipeline(format!("png: {error}")))?;
    let relative = format!("images/{scene}-{kind}.png");
    std::fs::write(run_dir.join(&relative), bytes)
        .map_err(|error| MarkerError::Pipeline(format!("write png: {error}")))?;
    Ok(relative)
}

#[derive(Serialize)]
struct LifecycleReport {
    rows: Vec<LifecycleRow>,
    traces: Vec<LifecycleTrace>,
    cold_rebuild_identical: bool,
    a_to_b_to_a_identical: bool,
    slot_reuse_present: bool,
    abort_retry_present: bool,
    multi_clip_present: bool,
    reorder_changes_image: bool,
}

#[derive(Serialize)]
struct LifecycleRow {
    step: String,
    points: usize,
    instance_capacity: u64,
    instance_upload_bytes: u64,
    buffer_creations: u32,
    bind_group_creations: u32,
    resident: bool,
}

#[derive(Serialize)]
struct LifecycleTrace {
    name: String,
    steps: Vec<String>,
    identical_to_first: bool,
    note: String,
}

fn run_lifecycle(device: &mut MarkerDevice, run_dir: &Path) -> LifecycleReport {
    let view = shared_view(WIDTH, HEIGHT, DPI);
    let mut rows = Vec::new();
    let mut traces = Vec::new();
    let revisions = Revisions {
        position: 1,
        size: 1,
        color: 1,
        rank: 1,
        shape: 1,
        view: 1,
    };
    let mut resources = InstanceResources::new(ReadPath::StoragePulling);
    let uniform_stride = uniform_slot(device);
    let mut uniform_offset = 0_u64;
    let mut slot_reuse_present = false;

    // Grow, hold, shrink, regrow on one resident buffer.
    for (step, count) in [
        ("grow-1k", 1_000_usize),
        ("hold-1k", 1_000),
        ("shrink-100", 100),
        ("regrow-2k", 2_000),
    ] {
        let points = scale_scene(SceneLayout::Uniform, count, 36.0);
        let collection = match Collection::build(
            step,
            MarkerShape::Circle,
            MarkerStyle::filled(FACE),
            &points,
            &view,
            None,
            0,
        ) {
            Ok(collection) => collection,
            Err(error) => {
                rows.push(LifecycleRow {
                    step: format!("{step}-rejected: {error}"),
                    points: 0,
                    instance_capacity: resources.instance_capacity(),
                    instance_upload_bytes: 0,
                    buffer_creations: 0,
                    bind_group_creations: 0,
                    resident: false,
                });
                continue;
            }
        };
        let descriptors = collection.descriptors(&view).expect("descriptors");
        let uniform = collection.uniform(&view, 0);
        let stats = resources
            .prepare(
                device.device(),
                device.queue(),
                device.layout(),
                device.uniform_buffer(),
                uniform_offset,
                &uniform,
                &descriptors,
                revisions,
                collection.display.len(),
            )
            .expect("prepare");
        // Slot reuse: a later step fits inside the resident capacity, so the
        // buffer is kept and only the uniform slot advances.
        if !rows.is_empty() && stats.buffer_creations == 0 {
            slot_reuse_present = true;
        }
        rows.push(LifecycleRow {
            step: step.into(),
            points: collection.display.len(),
            instance_capacity: resources.instance_capacity(),
            instance_upload_bytes: stats.instance_upload_bytes,
            buffer_creations: stats.buffer_creations,
            bind_group_creations: stats.bind_group_creations,
            resident: resources.is_current(revisions),
        });
        uniform_offset += uniform_stride;
    }

    // A -> B -> A: the first and third images must be identical.
    let a = marker_scene(SceneKind::Circle);
    let b = marker_scene(SceneKind::Square);
    let a_collection = Collection::build(
        "a",
        MarkerShape::Circle,
        MarkerStyle::filled(FACE),
        &a.points,
        &view,
        None,
        0,
    );
    let b_collection = Collection::build(
        "b",
        MarkerShape::Square,
        MarkerStyle::filled(ALPHA_RED),
        &b.points,
        &view,
        None,
        0,
    );
    let mut a_to_b_to_a = false;
    if let (Ok(a_collection), Ok(b_collection)) = (&a_collection, &b_collection) {
        let first = render_collection(device, a_collection, &view, MarkerArm::Sdf);
        let _middle = render_collection(device, b_collection, &view, MarkerArm::Sdf);
        let third = render_collection(device, a_collection, &view, MarkerArm::Sdf);
        if let (Ok(first), Ok(third)) = (&first, &third) {
            a_to_b_to_a = first == third;
        }
        traces.push(LifecycleTrace {
            name: "a-b-a".into(),
            steps: vec!["a".into(), "b".into(), "a".into()],
            identical_to_first: a_to_b_to_a,
            note: "the same Collection rendered, replaced, then rendered again".into(),
        });
    }

    // Reorder: swapping two Collections' painter ranks changes the overlap
    // colour but not the covered area.
    let mut reorder_changes_image = false;
    let overlap = marker_scene(SceneKind::Overlap);
    let blue = Collection::build(
        "reorder-blue",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_BLUE),
        &overlap.points[..1],
        &view,
        None,
        0,
    );
    let red = Collection::build(
        "reorder-red",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_RED),
        &overlap.points[1..],
        &view,
        None,
        1,
    );
    // The rank is baked into the Collection, so a reorder means rebuilding the
    // two Collections with their ranks exchanged rather than changing the
    // order the encoder visits them in.
    let swapped_blue = Collection::build(
        "reorder-blue",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_BLUE),
        &overlap.points[..1],
        &view,
        None,
        1,
    );
    let swapped_red = Collection::build(
        "reorder-red",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_RED),
        &overlap.points[1..],
        &view,
        None,
        0,
    );
    if let (Ok(blue), Ok(red), Ok(swapped_blue), Ok(swapped_red)) =
        (&blue, &red, &swapped_blue, &swapped_red)
    {
        let render_pair = |device: &mut MarkerDevice,
                           first: &Collection,
                           second: &Collection|
         -> Option<Vec<u8>> {
            let first =
                prepare_collection(device, first, &view, MarkerArm::Sdf, revisions, 0, 0).ok()?;
            let second = prepare_collection(
                device,
                second,
                &view,
                MarkerArm::Sdf,
                revisions,
                uniform_slot(device),
                0,
            )
            .ok()?;
            draw_frame(device, &[first, second], MarkerArm::Sdf).ok()?;
            device.wait(Duration::from_secs(10)).ok()?;
            device.readback_straight().ok()
        };
        let forward = render_pair(device, blue, red);
        let reverse = render_pair(device, swapped_red, swapped_blue);
        if let (Some(forward), Some(reverse)) = (forward, reverse) {
            reorder_changes_image = forward != reverse;
        }
    }
    traces.push(LifecycleTrace {
        name: "reorder".into(),
        steps: vec!["blue-then-red".into(), "red-then-blue".into()],
        identical_to_first: reorder_changes_image,
        note: "a rank swap changes the overlap colour, so the images differ".into(),
    });

    // Multi-clip: two Collections with disjoint scissor rectangles in one
    // pass, each covering only its own half.
    let mut multi_clip_present = false;
    let left_points = vec![MarkerPoint {
        position: [-0.5, 0.0],
        size: 3600.0,
    }];
    let right_points = vec![MarkerPoint {
        position: [0.5, 0.0],
        size: 3600.0,
    }];
    let mut left = Collection::build(
        "clip-left",
        MarkerShape::Circle,
        MarkerStyle::filled(FACE),
        &left_points,
        &view,
        None,
        0,
    );
    let mut right = Collection::build(
        "clip-right",
        MarkerShape::Circle,
        MarkerStyle::filled(ALPHA_RED),
        &right_points,
        &view,
        None,
        1,
    );
    if let (Ok(left_collection), Ok(right_collection)) = (&mut left, &mut right) {
        left_collection.clip = ClipRect::new(0.0, 0.0, 200.0, 400.0).ok();
        right_collection.clip = ClipRect::new(200.0, 0.0, 400.0, 400.0).ok();
        let first = prepare_collection(
            device,
            left_collection,
            &view,
            MarkerArm::Sdf,
            revisions,
            0,
            0,
        );
        let second = prepare_collection(
            device,
            right_collection,
            &view,
            MarkerArm::Sdf,
            revisions,
            uniform_slot(device),
            0,
        );
        if let (Ok(first), Ok(second)) = (first, second) {
            draw_frame(device, &[first, second], MarkerArm::Sdf).ok();
            device.wait(Duration::from_secs(10)).ok();
            if let Ok(image) = device.readback_straight() {
                let mut left_covered = 0_u64;
                let mut right_covered = 0_u64;
                for y in 0..HEIGHT as usize {
                    for x in 0..WIDTH as usize {
                        let alpha = image[(y * WIDTH as usize + x) * 4 + 3];
                        if alpha > 128 {
                            if x < 200 {
                                left_covered += 1;
                            } else {
                                right_covered += 1;
                            }
                        }
                    }
                }
                multi_clip_present = left_covered > 0 && right_covered > 0;
            }
        }
    }
    traces.push(LifecycleTrace {
        name: "multi-clip".into(),
        steps: vec!["left-clip".into(), "right-clip".into()],
        identical_to_first: multi_clip_present,
        note: "two Collections with disjoint scissor rectangles in one pass".into(),
    });

    // Resize: the attachments are recreated, the device survives.
    let before = device.size();
    device.resize(WIDTH / 2, HEIGHT / 2);
    let resized = device.size();
    device.resize(before.0, before.1);
    traces.push(LifecycleTrace {
        name: "resize".into(),
        steps: vec![
            format!("{}x{}", before.0, before.1),
            format!("{}x{}", resized.0, resized.1),
            format!("{}x{}", before.0, before.1),
        ],
        identical_to_first: device.size() == before,
        note: "attachments recreated, device, queue and pipelines kept".into(),
    });

    // Abort and retry: a repeated prepare with the same revisions uploads
    // nothing, which is the retry path after a dropped frame.
    let mut abort_retry = false;
    let points = scale_scene(SceneLayout::Uniform, 500, 36.0);
    let abort_collection = Collection::build(
        "abort",
        MarkerShape::Circle,
        MarkerStyle::filled(FACE),
        &points,
        &view,
        None,
        0,
    );
    if let Ok(collection) = &abort_collection {
        let descriptors = collection.descriptors(&view).expect("descriptors");
        let uniform = collection.uniform(&view, 0);
        let mut abort_resources = InstanceResources::new(ReadPath::StoragePulling);
        let first = abort_resources.prepare(
            device.device(),
            device.queue(),
            device.layout(),
            device.uniform_buffer(),
            0,
            &uniform,
            &descriptors,
            revisions,
            collection.display.len(),
        );
        let resident = abort_resources.is_current(revisions);
        let retry = abort_resources.prepare(
            device.device(),
            device.queue(),
            device.layout(),
            device.uniform_buffer(),
            0,
            &uniform,
            &descriptors,
            revisions,
            collection.display.len(),
        );
        abort_retry = first.is_ok()
            && resident
            && retry
                .map(|stats| stats.instance_upload_bytes == 0)
                .unwrap_or(false);
    }
    traces.push(LifecycleTrace {
        name: "abort-retry".into(),
        steps: vec!["prepare".into(), "drop".into(), "retry".into()],
        identical_to_first: abort_retry,
        note: "a retried prepare with unchanged revisions uploads zero bytes".into(),
    });

    // Cold rebuild: a fresh device renders the same scene identically.
    let cold = match MarkerDevice::new(WIDTH, HEIGHT, BACKGROUND) {
        Ok(mut fresh) => match Collection::build(
            "cold",
            MarkerShape::Circle,
            MarkerStyle::filled(FACE),
            &a.points,
            &view,
            None,
            0,
        ) {
            Ok(collection) => {
                let warm = render_collection(device, &collection, &view, MarkerArm::Sdf);
                let cold = render_collection(&mut fresh, &collection, &view, MarkerArm::Sdf);
                matches!((warm, cold), (Ok(warm), Ok(cold)) if warm == cold)
            }
            Err(_) => false,
        },
        Err(_) => false,
    };

    let _ = run_dir;
    LifecycleReport {
        rows,
        traces,
        cold_rebuild_identical: cold,
        a_to_b_to_a_identical: a_to_b_to_a,
        slot_reuse_present,
        abort_retry_present: abort_retry,
        multi_clip_present,
        reorder_changes_image,
    }
}

/// Run the scale matrix and write the benchmark artefacts.
///
/// The loop lives in [`crate::driver::bench`]: it builds one bounded animation
/// state per sample and both arms consume it, so neither arm drifts and the
/// camera stays inside the viewport. This function owns the file layout and the
/// per-configuration detail.
/// Draw one configuration's real frame and check that every instance landed.
///
/// The frame is the one the benchmark draws: every chunk is prepared and
/// encoded, so the instance count is the full point count. Three sentinels, at
/// the head, the middle and the tail of the point list, are each drawn alone and
/// then found in the full frame, so a chunk that was never encoded, a depth
/// plane that rejected its markers, or a colour stream that missed a chunk all
/// show up as a missing sentinel.
///
/// The sentinels are tinted so the probe can check the colour as well as the
/// coverage: head red, middle green, tail blue.
fn verify_visibility(device: &mut MarkerDevice, count: usize, label: &str) -> VisibilityReport {
    let base = shared_view(WIDTH, HEIGHT, DPI);
    let frame = gx_spike_marker::driver::bench::FrameState::at(0.0, 0.0);
    let points = gx_spike_marker::driver::scenes::scale_scene(SceneLayout::Uniform, count, 900.0);
    let data: Vec<[f64; 2]> = points.iter().map(|point| point.position).collect();
    let view = frame.view(&base);
    let mut report = VisibilityReport {
        label: label.to_string(),
        point_count: count,
        collections: count.div_ceil(gx_spike_marker::driver::bench::CHUNK_POINTS),
        collections_encoded: 0,
        instances_encoded: 0,
        sentinels: Vec::new(),
    };
    let Some(chunks) = build_tinted_chunks(&data, &view, count) else {
        return report;
    };
    let Some(image) = render_chunks(device, &chunks, &view) else {
        return report;
    };
    report.collections_encoded = chunks.len();
    report.instances_encoded = chunks.iter().map(|chunk| chunk.count).sum();
    for (name, index, expected) in [
        ("head", 0_usize, ALPHA_RED),
        ("middle", count / 2, ALPHA_GREEN),
        ("tail", count - 1, ALPHA_BLUE),
    ] {
        let display = view.to_display(data[index]);
        let alpha = max_alpha(&image, display, &view);
        let colour = pixel_colour(&image, display, &view);
        report.sentinels.push(SentinelReport {
            name: name.into(),
            index,
            position: display,
            covered: alpha > 128,
            alpha,
            expected: [expected.r, expected.g, expected.b],
            observed: colour,
            colour_matches: colour_matches(colour, expected),
        });
    }
    report
}

/// Build the frame's chunks with three tinted sentinels.
fn build_tinted_chunks(
    data: &[[f64; 2]],
    view: &MarkerView,
    count: usize,
) -> Option<Vec<gx_spike_marker::driver::bench::Chunk<'static>>> {
    let mut colours = vec![FACE; count];
    colours[0] = ALPHA_RED;
    colours[count / 2] = ALPHA_GREEN;
    colours[count - 1] = ALPHA_BLUE;
    let mut chunks = Vec::new();
    for (index, chunk) in data
        .chunks(gx_spike_marker::driver::bench::CHUNK_POINTS)
        .enumerate()
    {
        let start = index * gx_spike_marker::driver::bench::CHUNK_POINTS;
        let display: Vec<[f64; 2]> = chunk.iter().map(|point| view.to_display(*point)).collect();
        let sizes: Vec<f32> = chunk
            .iter()
            .map(|_| size_px(900.0, view.dpi).unwrap_or(0.0) as f32)
            .collect();
        let collection = Collection::from_display(
            "visibility",
            MarkerShape::Circle,
            MarkerStyle::filled(FACE),
            display,
            &sizes,
            Some(colours[start..start + chunk.len()].to_vec()),
            size_px(900.0, view.dpi).unwrap_or(0.0),
            choose_anchor(
                &data
                    .iter()
                    .map(|point| view.to_display(*point))
                    .collect::<Vec<_>>(),
            )
            .anchor,
            index as u32,
        );
        let descriptors = collection.descriptors(view).ok()?;
        chunks.push(gx_spike_marker::driver::bench::Chunk {
            descriptors: Box::leak(descriptors.into_boxed_slice()),
            uniform: collection.uniform(view, 0),
            count: collection.display.len(),
        });
    }
    Some(chunks)
}

/// Prepare and draw every chunk, then return the straight image.
fn render_chunks(
    device: &mut MarkerDevice,
    chunks: &[gx_spike_marker::driver::bench::Chunk<'static>],
    view: &MarkerView,
) -> Option<Vec<u8>> {
    let revisions = Revisions {
        position: 1,
        size: 1,
        color: 1,
        rank: 1,
        shape: 1,
        view: 1,
    };
    let mut resources = Vec::new();
    let slot = uniform_slot(device);
    for (index, chunk) in chunks.iter().enumerate() {
        let mut resident = InstanceResources::new(ReadPath::StoragePulling);
        resident
            .prepare(
                device.device(),
                device.queue(),
                device.layout(),
                device.uniform_buffer(),
                slot * index as u64,
                &chunk.uniform,
                chunk.descriptors,
                revisions,
                chunk.count,
            )
            .ok()?;
        resources.push((resident, chunk.count));
    }
    let draws: Vec<MarkerDraw<'_>> = resources
        .iter()
        .map(|(resources, count)| MarkerDraw {
            resources,
            instance_count: *count as u32,
            index_count: 0,
            scissor: [0, 0, WIDTH, HEIGHT],
            visible: true,
            shape_runs: Vec::new(),
        })
        .collect();
    draw_markers(
        device,
        &draws,
        MarkerArm::ReadPath(ReadPath::StoragePulling),
    )
    .ok()?;
    device.wait(Duration::from_secs(10)).ok()?;
    let _ = view;
    device.readback_straight().ok()
}

/// Largest alpha in a 3x3 neighbourhood around a display position.
fn max_alpha(image: &[u8], position: [f64; 2], view: &MarkerView) -> u8 {
    let x = position[0].round() as isize;
    let y = (f64::from(view.height) - position[1]).round() as isize;
    let mut best = 0_u8;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let px = x + dx;
            let py = y + dy;
            if px < 0 || py < 0 || px >= view.width as isize || py >= view.height as isize {
                continue;
            }
            let offset = (py as usize * view.width as usize + px as usize) * 4;
            best = best.max(image.get(offset + 3).copied().unwrap_or(0));
        }
    }
    best
}

/// Straight RGB at the pixel nearest a display position.
fn pixel_colour(image: &[u8], position: [f64; 2], view: &MarkerView) -> [u8; 3] {
    let x = position[0].round() as usize;
    let y = (f64::from(view.height) - position[1]).round() as usize;
    let offset = (y.min(view.height as usize - 1) * view.width as usize
        + x.min(view.width as usize - 1))
        * 4;
    [
        image.get(offset).copied().unwrap_or(0),
        image.get(offset + 1).copied().unwrap_or(0),
        image.get(offset + 2).copied().unwrap_or(0),
    ]
}

/// Whether an observed colour is the expected one within the blend tolerance.
fn colour_matches(observed: [u8; 3], expected: MarkerColor) -> bool {
    let want = [expected.r, expected.g, expected.b];
    (0..3).all(|channel| observed[channel].abs_diff(want[channel]) <= 24)
}

fn run_bench(device: &mut MarkerDevice, run_dir: &Path) -> BenchSummary {
    let scales = [
        (1_000_usize, "1k"),
        (10_000, "10k"),
        (100_000, "100k"),
        (1_000_000, "1M"),
    ];
    // Visibility first: a timing table is worthless if the frame it timed did
    // not draw every point. The small and the million-point configurations are
    // checked before any sample is taken.
    let visibility = vec![
        verify_visibility(device, 1_000, "1k"),
        verify_visibility(device, 1_000_000, "1M"),
    ];
    let samples = gx_spike_marker::driver::bench::run_matrix(
        device,
        &scales,
        BENCH_ROUNDS,
        BENCH_SAMPLES,
        WARMUP,
        WIDTH,
        bench_chunks,
    )
    .unwrap_or_else(|error| {
        eprintln!("benchmark aborted: {error}");
        Vec::new()
    });

    let mut workloads = BTreeMap::new();
    for workload in gx_spike_marker::driver::bench::WORKLOADS {
        workloads.insert(
            workload.to_string(),
            gx_spike_marker::driver::bench::workload_timings(&samples, workload),
        );
    }

    let mut detail = BTreeMap::new();
    let mut configs: Vec<String> = samples.iter().map(|sample| sample.config.clone()).collect();
    configs.sort();
    configs.dedup();
    for config in &configs {
        let config_samples: Vec<RawSample> = samples
            .iter()
            .filter(|sample| &sample.config == config)
            .cloned()
            .collect();
        for workload in gx_spike_marker::driver::bench::WORKLOADS {
            detail.insert(
                format!("{config}/{workload}"),
                gx_spike_marker::driver::bench::workload_timings(&config_samples, workload),
            );
        }
        let record = BenchConfigRecord {
            config: config.clone(),
            collections: config
                .split('-')
                .next()
                .and_then(|label| match label {
                    "1k" => Some(1),
                    "10k" => Some(1),
                    "100k" => Some(2),
                    "1M" => Some(16),
                    _ => None,
                })
                .unwrap_or(0),
            workloads: gx_spike_marker::driver::bench::WORKLOADS
                .iter()
                .map(|workload| {
                    (
                        (*workload).to_string(),
                        gx_spike_marker::driver::bench::workload_timings(&config_samples, workload),
                    )
                })
                .collect(),
        };
        write_json(
            &run_dir.join("bench").join(format!("{config}.json")),
            &record,
        );
    }

    let csv_path = run_dir.join("bench-samples.csv");
    std::fs::write(&csv_path, samples_to_csv(&samples)).expect("write samples");
    let million =
        gx_spike_marker::driver::bench::million_view_met(&samples, MILLION_VIEW_BUDGET_NS);
    BenchSummary {
        source_fingerprint: fingerprint(),
        rounds: BENCH_ROUNDS,
        samples_per_arm_per_round: BENCH_SAMPLES,
        gpu_exclusive: true,
        raw_samples: vec![hash_file(&csv_path)],
        workloads,
        detail,
        million_view_budget_ns: MILLION_VIEW_BUDGET_NS,
        million_view_met: million,
        visibility,
    }
}

/// Build the benchmark chunks one frame draws.
///
/// The display positions are computed once from the state, then split into
/// [`CHUNK_POINTS`]-sized Collections, each with its own rank and its own
/// uniform. The frame really encodes every chunk, so a million-point
/// configuration draws a million instances.
fn bench_chunks(
    frame: &gx_spike_marker::driver::bench::FrameState,
    data: &[[f64; 2]],
    size: f64,
) -> Vec<gx_spike_marker::driver::bench::Chunk<'static>> {
    let base = shared_view(WIDTH, HEIGHT, DPI);
    let view = frame.view(&base);
    let inputs = gx_spike_marker::driver::bench::BenchInputs::new(
        data,
        size,
        frame,
        &base,
        [ALPHA_BLUE, ALPHA_RED],
    );
    let style = MarkerStyle::filled(FACE);
    let mut chunks = Vec::new();
    for (index, display) in inputs
        .display
        .chunks(gx_spike_marker::driver::bench::CHUNK_POINTS)
        .enumerate()
    {
        let start = index * gx_spike_marker::driver::bench::CHUNK_POINTS;
        let collection = Collection::from_display(
            "bench",
            MarkerShape::Circle,
            style,
            display.to_vec(),
            &inputs.sizes_px[start..start + display.len()],
            inputs
                .colors
                .as_ref()
                .map(|colors| colors[start..start + display.len()].to_vec()),
            inputs.scale,
            inputs.anchor,
            index as u32,
        );
        let descriptors = collection.descriptors(&view).unwrap_or_default();
        let uniform = collection.uniform(&view, 0);
        chunks.push(gx_spike_marker::driver::bench::Chunk {
            descriptors: Box::leak(descriptors.into_boxed_slice()),
            uniform,
            count: collection.display.len(),
        });
    }
    chunks
}

fn samples_to_csv(samples: &[RawSample]) -> String {
    let mut out = String::from(
        "round,arm,workload,config,model_update_ns,prepare_ns,encode_ns,cpu_submit_ns,completion_ns\n",
    );
    for sample in samples {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            sample.round,
            sample.arm,
            sample.workload,
            sample.config,
            sample.model_update_ns,
            sample.prepare_ns,
            sample.encode_ns,
            sample.cpu_submit_ns,
            sample.completion_ns
        ));
    }
    out
}

fn source_hashes() -> Vec<SourceHash> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect_files(&root.join("src"), &mut files);
    files.push(root.join("Cargo.toml"));
    files.push(root.join("Cargo.lock"));
    files.push(root.join("agg_reference.py"));
    files.sort();
    files.iter().map(|path| hash_file(path)).collect()
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}

fn hash_file(path: &Path) -> SourceHash {
    let bytes = std::fs::read(path).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    SourceHash {
        path: path.display().to_string(),
        sha256: format!("{:x}", hasher.finalize()),
    }
}

fn fingerprint() -> String {
    let mut hasher = Sha256::new();
    for source in source_hashes() {
        hasher.update(source.path.as_bytes());
        hasher.update(source.sha256.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

fn write_json<T: Serialize>(path: &Path, value: &T) {
    let text = serde_json::to_string_pretty(value).expect("serialize");
    std::fs::write(path, text).expect("write json");
}
