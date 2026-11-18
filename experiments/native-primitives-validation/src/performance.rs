//! Performance mode: paired GX workload experiments at the task book's
//! endpoints.
//!
//! Each scene is rendered in a fixed workload order. Every sample records the
//! raw endpoints so the Python side can pair rounds and compute ratios without
//! re-deriving anything.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, LutSpec, Origin, TexelRect,
};
use matplotlib_gx_core::render::primitives::marker::{MarkerColor, MarkerDraw, MarkerGeometry};
use matplotlib_gx_core::render::{OffscreenRenderer, SceneFrame, SceneItem};
use matplotlib_gx_core::solve::LinearTransform;

use crate::gx;
use crate::json::Value;
use crate::lock::GpuLock;
use crate::scenes::{Lcg, MarkerLayer, Rgba, Shape};
use crate::{HEIGHT, WIDTH, ns_since};

/// One workload the driver can apply to a scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workload {
    /// Nothing changes between frames.
    Static,
    /// Only the view changes.
    View,
    /// Only colours change.
    Color,
    /// Only marker sizes change.
    Size,
    /// A fraction of positions changes.
    Positions,
    /// Only the norm changes.
    NormOnly,
    /// Only the LUT changes.
    LutOnly,
    /// A fraction of image data changes through a dirty rectangle.
    DataRegion,
    /// The whole image payload is replaced.
    DataFull,
    /// The image dimensions change.
    DimensionChange,
    /// Only fill geometry changes.
    Geometry,
    /// Only the painter order changes.
    OrderChange,
}

impl Workload {
    /// Stable name for evidence files.
    pub fn name(self) -> &'static str {
        match self {
            Self::Static => "static",
            Self::View => "view",
            Self::Color => "color",
            Self::Size => "size",
            Self::Positions => "positions",
            Self::NormOnly => "norm_only",
            Self::LutOnly => "lut_only",
            Self::DataRegion => "data_region",
            Self::DataFull => "data_full",
            Self::DimensionChange => "dimension_change",
            Self::Geometry => "geometry",
            Self::OrderChange => "order_change",
        }
    }
}

/// One performance scene: a built scene plus the workloads it supports.
pub struct PerfScene {
    /// Stable name.
    pub name: String,
    /// Marker points, when the scene is a marker scene.
    pub points: Vec<[f64; 2]>,
    /// Marker shape.
    pub shape: Shape,
    /// Marker size in points squared.
    pub size: f64,
    /// Image side, when the scene is an image scene.
    pub image_side: u32,
    /// Workloads to run.
    pub workloads: Vec<Workload>,
    /// Visible marker count, for the evidence record.
    pub visible_markers: usize,
}

fn marker_perf(name: &str, count: usize, seed: u64) -> PerfScene {
    let mut rng = Lcg::new(seed);
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        points.push([rng.next_range(0.0, 800.0), rng.next_range(0.0, 600.0)]);
    }
    PerfScene {
        name: name.to_owned(),
        points,
        shape: Shape::Circle,
        size: 25.0,
        image_side: 0,
        workloads: vec![
            Workload::Static,
            Workload::View,
            Workload::Color,
            Workload::Size,
            Workload::Positions,
        ],
        visible_markers: count,
    }
}

fn image_perf(name: &str, side: u32) -> PerfScene {
    PerfScene {
        name: name.to_owned(),
        points: Vec::new(),
        shape: Shape::Circle,
        size: 0.0,
        image_side: side,
        workloads: vec![
            Workload::Static,
            Workload::View,
            Workload::NormOnly,
            Workload::LutOnly,
            Workload::DataRegion,
            Workload::DataFull,
            Workload::DimensionChange,
        ],
        visible_markers: 0,
    }
}

/// Scenes for one scale.
pub fn scenes(scale: &str) -> Vec<PerfScene> {
    match scale {
        "formal" => vec![
            marker_perf("marker-1k", 1_000, 3),
            marker_perf("marker-100k", 100_000, 5),
            image_perf("image-256", 256),
            image_perf("image-1024", 1024),
        ],
        _ => vec![
            marker_perf("marker-1k", 1_000, 3),
            image_perf("image-256", 256),
        ],
    }
}

/// Frames per round and rounds per arm.
pub struct Sampling {
    /// Warmup frames per round.
    pub warmup: usize,
    /// Measured frames per round.
    pub frames: usize,
    /// Number of rounds.
    pub rounds: usize,
}

impl Sampling {
    /// Sampling for one scale label.
    pub fn for_scale(scale: &str) -> Self {
        match scale {
            "formal" => Self {
                warmup: 60,
                frames: 200,
                rounds: 5,
            },
            _ => Self {
                warmup: 20,
                frames: 50,
                rounds: 2,
            },
        }
    }
}

struct MarkerState {
    scene: matplotlib_gx_core::render::primitives::marker::MarkerScene,
    handle: matplotlib_gx_core::render::primitives::marker::MarkerHandle,
    base: Vec<[f64; 2]>,
    size: f64,
}

struct ImageState {
    scene: ImageScene,
    handle: matplotlib_gx_core::render::primitives::image::ImageHandle,
    base: Vec<f32>,
    side: u32,
    style: ImageStyle,
    draw: ImageDraw,
    dimension_flip: bool,
}

fn image_style(side: u32) -> ImageStyle {
    let _ = side;
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Upper,
        lut: gx::ramp_lut(8),
    }
}

fn alt_lut() -> LutSpec {
    let bins = 8_u32;
    let mut data = Vec::with_capacity((bins as usize + 3) * 4);
    for index in 0..bins {
        let value = ((index * 255) / (bins - 1).max(1)) as u8;
        data.extend_from_slice(&[0, value, 255 - value, 255]);
    }
    data.extend_from_slice(&[10, 20, 30, 40]);
    data.extend_from_slice(&[50, 60, 70, 80]);
    data.extend_from_slice(&[200, 210, 220, 0]);
    LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("alt lut"))
}

/// Run one scene's workload matrix and append raw samples to `raw`.
#[allow(clippy::too_many_lines)]
fn run_scene(
    renderer: &mut OffscreenRenderer,
    spec: &PerfScene,
    sampling: &Sampling,
    raw: &mut std::fs::File,
    round_log: &mut Vec<Value>,
) -> Result<(), String> {
    let mut marker_state = None;
    let mut image_state = None;
    let mut order: Vec<SceneItem> = Vec::new();

    if !spec.points.is_empty() {
        let mut scene = matplotlib_gx_core::render::primitives::marker::MarkerScene::new();
        let handle = scene
            .insert(
                spec.points.clone(),
                MarkerGeometry {
                    shape: match spec.shape {
                        Shape::Circle => {
                            matplotlib_gx_core::render::primitives::marker::MarkerShape::Circle
                        }
                        Shape::Square => {
                            matplotlib_gx_core::render::primitives::marker::MarkerShape::Square
                        }
                        Shape::Triangle => {
                            matplotlib_gx_core::render::primitives::marker::MarkerShape::Triangle
                        }
                    },
                    size: spec.size,
                    dpi: crate::DPI,
                },
                matplotlib_gx_core::render::primitives::marker::MarkerStyle::filled(
                    MarkerColor::new(30, 120, 200, 200),
                ),
            )
            .map_err(|e| format!("marker insert: {e}"))?;
        order.push(SceneItem::Marker(handle));
        marker_state = Some(MarkerState {
            scene,
            handle,
            base: spec.points.clone(),
            size: spec.size,
        });
    }

    if spec.image_side > 0 {
        let side = spec.image_side;
        let base = crate::scenes::field(side, side, 7);
        let mut scene = ImageScene::new();
        let style = image_style(side);
        let handle = scene
            .insert((side, side), ImageData::Scalar(base.clone()), style.clone())
            .map_err(|e| format!("image insert: {e}"))?;
        order.push(SceneItem::Image(0));
        image_state = Some(ImageState {
            scene,
            handle,
            base,
            side,
            style,
            draw: ImageDraw::new([0.0, f64::from(side), 0.0, f64::from(side)]),
            dimension_flip: false,
        });
    }

    let base_view = LinearTransform::new(
        [0.0, f64::from(WIDTH)],
        [0.0, f64::from(HEIGHT)],
        [f64::from(WIDTH), f64::from(HEIGHT)],
    )
    .map_err(|e| format!("view: {e}"))?;
    let image_view = LinearTransform::new(
        [0.0, f64::from(spec.image_side.max(1))],
        [0.0, f64::from(spec.image_side.max(1))],
        [f64::from(WIDTH), f64::from(HEIGHT)],
    )
    .map_err(|e| format!("image view: {e}"))?;
    let view = if spec.image_side > 0 {
        image_view
    } else {
        base_view
    };

    for workload in &spec.workloads {
        for round in 0..sampling.rounds {
            let arm = if round % 2 == 0 { "AB" } else { "BA" };
            for frame in 0..sampling.warmup + sampling.frames {
                let measured = frame >= sampling.warmup;
                let index = frame - sampling.warmup.min(frame);
                let model_ns;
                let mut frame_view = view;
                let frame_order = order.clone();

                let start = Instant::now();
                match workload {
                    Workload::Static => {}
                    Workload::View => {
                        let shift = (frame % 20) as f64 * 0.5;
                        let (xmin, xmax) = if spec.image_side > 0 {
                            (shift, f64::from(spec.image_side) + shift)
                        } else {
                            (shift, f64::from(WIDTH) + shift)
                        };
                        let (ymin, ymax) = if spec.image_side > 0 {
                            (0.0, f64::from(spec.image_side))
                        } else {
                            (0.0, f64::from(HEIGHT))
                        };
                        frame_view = LinearTransform::new(
                            [xmin, xmax],
                            [ymin, ymax],
                            [f64::from(WIDTH), f64::from(HEIGHT)],
                        )
                        .map_err(|e| format!("view: {e}"))?;
                    }
                    Workload::Color => {
                        if let Some(state) = marker_state.as_mut() {
                            let alpha = if frame % 2 == 0 { 200 } else { 120 };
                            let face = if frame % 2 == 0 {
                                MarkerColor::new(30, 120, 200, alpha)
                            } else {
                                MarkerColor::new(200, 80, 40, alpha)
                            };
                            state
                                .scene
                                .set_style(
                                    state.handle,
                                    matplotlib_gx_core::render::primitives::marker::MarkerStyle::filled(
                                        face,
                                    ),
                                )
                                .map_err(|e| format!("marker restyle: {e}"))?;
                        }
                    }
                    Workload::Size => {
                        if let Some(state) = marker_state.as_mut() {
                            let size = if frame % 2 == 0 {
                                state.size
                            } else {
                                state.size * 1.5
                            };
                            state
                                .scene
                                .set_geometry(
                                    state.handle,
                                    MarkerGeometry {
                                        shape: matplotlib_gx_core::render::primitives::marker::MarkerShape::Circle,
                                        size,
                                        dpi: crate::DPI,
                                    },
                                )
                                .map_err(|e| format!("marker reshape: {e}"))?;
                        }
                    }
                    Workload::Positions => {
                        if let Some(state) = marker_state.as_mut() {
                            let mut points = state.base.clone();
                            let stride = 100usize;
                            let salt = (frame as f64) * 0.37;
                            for point in points.iter_mut().step_by(stride) {
                                point[0] = (point[0] + salt) % f64::from(WIDTH);
                            }
                            state
                                .scene
                                .set_positions(state.handle, points)
                                .map_err(|e| format!("marker move: {e}"))?;
                        }
                    }
                    Workload::NormOnly => {
                        if let Some(state) = image_state.as_mut() {
                            state.style.vmin = if frame % 2 == 0 { 0.0 } else { 0.1 };
                            state.style.vmax = if frame % 2 == 0 { 1.0 } else { 0.9 };
                            state
                                .scene
                                .set_style(state.handle, state.style.clone())
                                .map_err(|e| format!("image restyle: {e}"))?;
                        }
                    }
                    Workload::LutOnly => {
                        if let Some(state) = image_state.as_mut() {
                            state.style.lut = if frame % 2 == 0 {
                                gx::ramp_lut(8)
                            } else {
                                alt_lut()
                            };
                            state
                                .scene
                                .set_style(state.handle, state.style.clone())
                                .map_err(|e| format!("image relut: {e}"))?;
                        }
                    }
                    Workload::DataRegion => {
                        if let Some(state) = image_state.as_mut() {
                            let side = state.side;
                            let edge = (side / 10).max(1);
                            let x0 = (frame as u32 * 7) % (side - edge + 1);
                            let y0 = (frame as u32 * 11) % (side - edge + 1);
                            let mut values = Vec::with_capacity((edge * edge) as usize);
                            for i in 0..(edge * edge) {
                                values
                                    .push(((i as f32 * 0.017 + frame as f32 * 0.013).fract()).abs());
                            }
                            state
                                .scene
                                .update_region(
                                    state.handle,
                                    TexelRect {
                                        x0,
                                        y0,
                                        x1: x0 + edge,
                                        y1: y0 + edge,
                                    },
                                    ImageData::Scalar(values),
                                )
                                .map_err(|e| format!("image region: {e}"))?;
                        }
                    }
                    Workload::DataFull => {
                        if let Some(state) = image_state.as_mut() {
                            let mut next = state.base.clone();
                            let salt = 0.013 * (frame as f32 + 1.0);
                            for (i, value) in next.iter_mut().enumerate() {
                                if i % 10 == 0 {
                                    *value = (*value + salt).fract().abs();
                                }
                            }
                            let side = state.side;
                            state
                                .scene
                                .set_data(state.handle, (side, side), ImageData::Scalar(next))
                                .map_err(|e| format!("image replace: {e}"))?;
                        }
                    }
                    Workload::DimensionChange => {
                        if let Some(state) = image_state.as_mut() {
                            let side = if state.dimension_flip {
                                state.side
                            } else {
                                state.side / 2
                            };
                            state.dimension_flip = !state.dimension_flip;
                            let values = crate::scenes::field(side, side, 7);
                            state
                                .scene
                                .set_data(state.handle, (side, side), ImageData::Scalar(values))
                                .map_err(|e| format!("image dims: {e}"))?;
                        }
                    }
                    Workload::Geometry | Workload::OrderChange => {}
                }
                model_ns = ns_since(start);

                let frame_start = Instant::now();
                let report = if spec.image_side > 0 {
                    let state = image_state.as_ref().ok_or("image state missing")?;
                    let handles = [state.handle];
                    let draws = [state.draw];
                    let mut scene_frame = SceneFrame::new(frame_view, &frame_order);
                    scene_frame.images = &state.scene;
                    scene_frame.image_order = &handles;
                    scene_frame.image_draws = &draws;
                    renderer
                        .draw_scene_depth(scene_frame)
                        .map_err(|e| format!("draw: {e}"))?
                } else {
                    let state = marker_state.as_ref().ok_or("marker state missing")?;
                    let handles = [state.handle];
                    let draws = [MarkerDraw::new()];
                    let mut scene_frame = SceneFrame::new(frame_view, &frame_order);
                    scene_frame.markers = &state.scene;
                    scene_frame.marker_order = &handles;
                    scene_frame.marker_draws = &draws;
                    renderer
                        .draw_scene_depth(scene_frame)
                        .map_err(|e| format!("draw: {e}"))?
                };
                let frame_cpu_ns = ns_since(frame_start);
                renderer
                    .wait_for_last_draw(Duration::from_secs(60))
                    .map_err(|e| format!("wait: {e}"))?;
                let completion_ns = ns_since(frame_start);

                if measured {
                    let (upload_bytes, draws, points_scanned) = if spec.image_side > 0 {
                        (
                            report.image.upload_bytes(),
                            report.image.draws,
                            report.image.texture_ops,
                        )
                    } else {
                        (
                            report.marker.upload_bytes(),
                            report.marker.draws,
                            report.marker.points_scanned,
                        )
                    };
                    let line = Value::object([
                        ("run", "native-primitives-validation".into()),
                        ("scene", spec.name.as_str().into()),
                        ("workload", workload.name().into()),
                        ("round", round.into()),
                        ("arm", arm.into()),
                        ("frame_index", index.into()),
                        ("scale", if sampling.frames >= 200 { "formal" } else { "small" }.into()),
                        ("visible_markers", spec.visible_markers.into()),
                        ("model_update_ns", model_ns.into()),
                        ("prepare_ns", (report.cpu.prepare.as_nanos() as u64).into()),
                        ("encode_ns", (report.cpu.encode.as_nanos() as u64).into()),
                        ("submit_ns", (report.cpu.submit.as_nanos() as u64).into()),
                        ("frame_cpu_ns", frame_cpu_ns.into()),
                        ("frame_completion_ns", completion_ns.into()),
                        ("gpu_ns", Value::Null),
                        ("upload_bytes", upload_bytes.into()),
                        ("draws", draws.into()),
                        ("points_scanned", points_scanned.into()),
                        ("submits", report.depth.submits.into()),
                    ]);
                    writeln!(raw, "{}", line.to_json()).map_err(|e| e.to_string())?;
                }
            }
            round_log.push(Value::object([
                ("scene", spec.name.as_str().into()),
                ("workload", workload.name().into()),
                ("round", round.into()),
                ("arm", arm.into()),
                ("frames", sampling.frames.into()),
                ("warmup", sampling.warmup.into()),
            ]));
        }
    }
    Ok(())
}

/// Run the performance matrix into `out_dir`.
///
/// # Errors
///
/// A message when the lock, a render or a write fails.
pub fn run(out_dir: &Path, scale: &str, hold_lock: bool) -> Result<(), String> {
    let _lock = if hold_lock {
        Some(GpuLock::acquire("npv-driver/performance", crate::lock::DEFAULT_WAIT)?)
    } else {
        None
    };
    let sampling = Sampling::for_scale(scale);
    let scene_dir = out_dir.join("scenes");
    std::fs::create_dir_all(&scene_dir).map_err(|e| e.to_string())?;
    let mut renderer = gx::renderer(WIDTH, HEIGHT, [255, 255, 255, 255])?;
    eprintln!("renderer identity: {:?}", renderer.info());
    let raw_path = out_dir.join("raw.jsonl");
    let mut raw = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&raw_path)
        .map_err(|e| e.to_string())?;
    let mut rounds = Vec::new();
    let mut identity = Value::object([
        ("scale", scale.into()),
        ("width", WIDTH.into()),
        ("height", HEIGHT.into()),
        ("dpi", crate::DPI.into()),
        ("warmup", sampling.warmup.into()),
        ("frames", sampling.frames.into()),
        ("rounds", sampling.rounds.into()),
    ]);
    identity.set(
        "renderer",
        Value::object([
            ("adapter", renderer.info().adapter.as_str().into()),
            ("backend", renderer.info().backend.as_str().into()),
            ("device_type", renderer.info().device_type.as_str().into()),
            ("driver", renderer.info().driver.as_str().into()),
            ("format", renderer.info().format.as_str().into()),
            ("sample_count", renderer.info().sample_count.into()),
        ]),
    );
    std::fs::write(
        out_dir.join("identity.json"),
        identity.to_json_pretty(),
    )
    .map_err(|e| e.to_string())?;

    for spec in scenes(scale) {
        // A short warmup so the first measured frame is not a cold build.
        run_scene(&mut renderer, &spec, &sampling, &mut raw, &mut rounds)?;
        println!("measured {}", spec.name);
    }
    std::fs::write(
        out_dir.join("rounds.json"),
        Value::Array(rounds).to_json_pretty(),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// A frame borrowing nothing but the order, for scenes with no primitives.
pub fn empty_frame(view: LinearTransform, order: &[SceneItem]) -> SceneFrame<'_> {
    SceneFrame::new(view, order)
}

/// Unused placeholder to keep the marker layer type reachable from this module.
pub fn _layer_marker(_layer: &MarkerLayer, _rgba: Rgba) {}
