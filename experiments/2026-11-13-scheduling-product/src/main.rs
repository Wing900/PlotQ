//! Round-3 product verification driver.
//!
//! Builds against the live product tree (`src-core/gx-engine`), never a frozen
//! copy. It reads the frozen `gx.scheduling.workload/1` inputs and writes
//! `gx.scheduling.result/1` extended with the arm, requested strategy and
//! resource mode actually exercised.
//!
//! Usage:
//!
//! ```text
//! scheduling-product-verify <workload.json> <out.json> --arm <arm> [--verify <rgba>] [--run-id <id>] [--producer-version <rev>]
//! scheduling-product-verify --list-arms
//! ```
//!
//! The measured endpoint matches round 2: it starts before the data update (when
//! the workload asks for one) and ends after `wait_for_last_draw`; update, draw
//! and wait are timed separately. Nothing is read back inside the loop.
//!
//! `render_once` and `read_image` are the only places that touch the product's
//! strategy selection. When A publishes the policy API, add the missing arms
//! there and nowhere else.

#![recursion_limit = "256"]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use matplotlib_gx_core::render::composite::{Background, FrameReport, LayerPaint, Paint, Srgba8};
use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineDash, LineJoin};
use matplotlib_gx_core::render::{
    Antialiasing, LineAppearance, LineRenderRequest, LineView, OffscreenRenderer, RenderImage,
    RendererConfig, counters,
};
#[cfg(feature = "arena")]
use matplotlib_gx_core::render::StorageStrategy;
use serde::Deserialize;
use serde_json::json;

const WAIT_TIMEOUT: Duration = Duration::from_secs(10);
const SCHEMA: &str = "gx.scheduling.workload/1";
const RESULT_SCHEMA: &str = "gx.scheduling.result/1";

#[allow(unsafe_code)]
mod memory {
    use core::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub(super) fn peak_rss_bytes() -> Option<u64> {
        let mut counters = ProcessMemoryCounters::default();
        counters.cb = core::mem::size_of::<ProcessMemoryCounters>() as u32;
        // SAFETY: both calls take the current process pseudo-handle and a
        // correctly sized, writable structure; the handle is never closed.
        let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
        (ok != 0).then_some(counters.peak_working_set_size as u64)
    }
}

/// One selectable verification arm. The name states semantic, resource mode and
/// strategy so a result row cannot be mistaken for another route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arm {
    OldTransparentIndependent,
    DepthTransparentIndependent,
    OpaqueArena,
    OpaqueIndependent,
    DepthTransparentArena,
}

const ARMS: [Arm; 5] = [
    Arm::OldTransparentIndependent,
    Arm::DepthTransparentIndependent,
    Arm::OpaqueArena,
    Arm::OpaqueIndependent,
    Arm::DepthTransparentArena,
];

impl Arm {
    fn parse(value: &str) -> Result<Self, String> {
        ARMS.iter().copied().find(|arm| arm.label() == value).ok_or_else(|| {
            format!(
                "unknown arm `{value}`; expected one of {}",
                ARMS.iter().map(|arm| arm.label()).collect::<Vec<_>>().join(", ")
            )
        })
    }

    fn label(self) -> &'static str {
        match self {
            Self::OldTransparentIndependent => "old-transparent-independent",
            Self::DepthTransparentIndependent => "depth-transparent-independent",
            Self::OpaqueArena => "opaque-arena",
            Self::OpaqueIndependent => "opaque-independent",
            Self::DepthTransparentArena => "depth-transparent-arena",
        }
    }

    fn semantic(self) -> &'static str {
        match self {
            Self::OldTransparentIndependent
            | Self::DepthTransparentIndependent
            | Self::DepthTransparentArena => "transparent",
            Self::OpaqueArena | Self::OpaqueIndependent => "opaque",
        }
    }

    fn resource_mode(self) -> &'static str {
        match self {
            Self::OpaqueArena | Self::DepthTransparentArena => "arena",
            _ => "independent",
        }
    }

    fn requested_strategy(self) -> &'static str {
        match self {
            Self::OldTransparentIndependent => "old-composite",
            Self::DepthTransparentIndependent | Self::DepthTransparentArena => "ordered-msaa",
            Self::OpaqueArena | Self::OpaqueIndependent => "opaque-single-pass",
        }
    }

    fn implemented(self) -> bool {
        match self {
            Self::OldTransparentIndependent | Self::OpaqueIndependent => true,
            Self::DepthTransparentIndependent => cfg!(feature = "depth"),
            // Arena selection is the constructor argument of
            // `OffscreenRenderer::new`, which A wires in from B's
            // patch. Until that constructor exists these two arms stay blocked.
            Self::OpaqueArena => cfg!(feature = "arena"),
            Self::DepthTransparentArena => cfg!(all(feature = "arena", feature = "depth")),
        }
    }
}

enum Command {
    ListArms,
    Run(Args),
}

struct Args {
    workload: PathBuf,
    output: PathBuf,
    arm: Arm,
    verify: Option<PathBuf>,
    run_id: String,
    producer_version: String,
}

fn parse_args() -> Result<Command, String> {
    let mut positional: Vec<PathBuf> = Vec::new();
    let mut arm = None;
    let mut verify = None;
    let mut run_id = String::new();
    let mut producer_version = String::from("unfrozen");
    let mut list = false;
    let mut iter = env::args_os().skip(1);
    while let Some(argument) = iter.next() {
        let text = argument.to_string_lossy().into_owned();
        match text.as_str() {
            "--arm" => {
                let value = iter.next().ok_or("--arm needs a value")?;
                arm = Some(Arm::parse(&value.to_string_lossy())?);
            }
            "--verify" => verify = Some(PathBuf::from(iter.next().ok_or("--verify needs a path")?)),
            "--run-id" => {
                run_id = iter.next().ok_or("--run-id needs a value")?.to_string_lossy().into_owned();
            }
            "--producer-version" => {
                producer_version = iter
                    .next()
                    .ok_or("--producer-version needs a value")?
                    .to_string_lossy()
                    .into_owned();
            }
            "--list-arms" => list = true,
            other if other.starts_with("--") => return Err(format!("unknown flag `{other}`")),
            _ => positional.push(PathBuf::from(argument)),
        }
    }
    if list {
        return Ok(Command::ListArms);
    }
    if positional.len() != 2 {
        return Err(
            "usage: scheduling-product-verify <workload.json> <out.json> --arm <arm> [--verify <rgba>] [--run-id <id>] [--producer-version <rev>]"
                .into(),
        );
    }
    let arm = arm.ok_or("--arm is required; run --list-arms to see the choices")?;
    Ok(Command::Run(Args {
        workload: positional.remove(0),
        output: positional.remove(0),
        arm,
        verify,
        run_id,
        producer_version,
    }))
}

#[derive(Debug, Deserialize)]
struct Workload {
    schema: String,
    id: String,
    scenario: String,
    semantic: String,
    mode: String,
    alpha: f64,
    frame: Frame,
    warmup_frames: usize,
    measured_frames: usize,
    artists: Vec<Artist>,
}

#[derive(Debug, Deserialize)]
struct Frame {
    width: u32,
    height: u32,
    dpi: f64,
    sample_count: u32,
    background: [u8; 4],
}

#[derive(Debug, Deserialize)]
struct Artist {
    #[allow(dead_code)]
    id: String,
    #[allow(dead_code)]
    rank: u32,
    zorder: f64,
    insertion_index: u64,
    color: [f64; 4],
    width_points: f64,
    cap: String,
    join: String,
    miter_limit: f64,
    dash: Option<Dash>,
    clip: Option<Clip>,
    points: Vec<[f64; 2]>,
    alt_points: Vec<[f64; 2]>,
}

#[derive(Debug, Deserialize)]
struct Dash {
    pattern: Vec<f64>,
    offset: f64,
    cap: String,
    join: String,
}

#[derive(Debug, Deserialize)]
struct Clip {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct Model {
    zorder: f64,
    insertion_index: u64,
    line: Line2D,
    base: Vec<[f64; 2]>,
    alt: Vec<[f64; 2]>,
    color: Srgba8,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
    dash: Option<LineDash>,
    clip: Option<ClipRect>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(cause) => {
            eprintln!("error: {cause}");
            ExitCode::FAILURE
        }
    }
}

fn cap_by_name(name: &str) -> Result<LineCap, Box<dyn std::error::Error>> {
    match name {
        "butt" => Ok(LineCap::Butt),
        "square" => Ok(LineCap::Square),
        "round" => Ok(LineCap::Round),
        other => Err(format!("unknown cap {other}").into()),
    }
}

fn join_by_name(name: &str) -> Result<LineJoin, Box<dyn std::error::Error>> {
    match name {
        "miter" => Ok(LineJoin::Miter),
        "bevel" => Ok(LineJoin::Bevel),
        "round" => Ok(LineJoin::Round),
        other => Err(format!("unknown join {other}").into()),
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        return Err("the product verification driver requires a release build".into());
    }
    let args = match parse_args()? {
        Command::ListArms => {
            for arm in ARMS {
                println!(
                    "{:<28} semantic={:<11} resources={:<11} strategy={:<18} {}",
                    arm.label(),
                    arm.semantic(),
                    arm.resource_mode(),
                    arm.requested_strategy(),
                    if arm.implemented() { "implemented" } else { "waiting on product API" }
                );
            }
            return Ok(());
        }
        Command::Run(args) => args,
    };

    let bytes = fs::read(&args.workload)?;
    let workload: Workload = serde_json::from_slice(&bytes)?;
    if workload.schema != SCHEMA {
        return Err(format!("unsupported workload schema {}", workload.schema).into());
    }
    if workload.frame.sample_count != 4 {
        return Err("this experiment is fixed at MSAA4".into());
    }
    if workload.semantic != args.arm.semantic() {
        return Err(format!(
            "workload semantic `{}` does not match arm `{}` ({})",
            workload.semantic,
            args.arm.label(),
            args.arm.semantic()
        )
        .into());
    }
    if !args.arm.implemented() {
        return Err(format!(
            "arm `{}` needs the product policy API that A has not published yet; see tmp/scheduling-product/shared/verification-checklist-c.md section 9",
            args.arm.label()
        )
        .into());
    }

    let mut renderer = build_renderer(
        RendererConfig {
            width: workload.frame.width,
            height: workload.frame.height,
            background_srgb8: workload.frame.background,
            antialiasing: Antialiasing::Msaa4,
                ..RendererConfig::default()
            },
        args.arm,
    )?;
    let info = renderer.info().clone();

    let view = LineView::from_ranges(
        [0.0, f64::from(workload.frame.width)],
        [0.0, f64::from(workload.frame.height)],
        [f64::from(workload.frame.width), f64::from(workload.frame.height)],
        workload.frame.dpi,
    )?;

    let mut models = Vec::with_capacity(workload.artists.len());
    for (index, artist) in workload.artists.iter().enumerate() {
        // Matplotlib's `to_rgba(color, alpha)` lets the artist alpha replace the
        // color's own alpha. The depth route draws request style and cannot read
        // `LayerPaint`, so the resolved alpha has to live in the style itself.
        let style = LineStyle {
            color: [
                artist.color[0] as f32,
                artist.color[1] as f32,
                artist.color[2] as f32,
                workload.alpha as f32,
            ],
            width_points: artist.width_points,
            visible: true,
        };
        let cap = cap_by_name(&artist.cap)?;
        let join = join_by_name(&artist.join)?;
        let dash = match &artist.dash {
            Some(dash) => Some(LineDash::new(
                &dash.pattern,
                dash.offset,
                cap_by_name(&dash.cap)?,
                join_by_name(&dash.join)?,
                artist.miter_limit as f32,
            )?),
            None => None,
        };
        let clip = match &artist.clip {
            Some(clip) => Some(ClipRect::from_display_pixels(
                clip.x,
                clip.y,
                clip.x + clip.width,
                clip.y + clip.height,
            )?),
            None => None,
        };
        let line = Line2D::new(
            LineId::new(index as u64 + 1),
            LineData::from_points(artist.points.clone()),
            style,
        )?;
        models.push(Model {
            zorder: artist.zorder,
            insertion_index: artist.insertion_index,
            line,
            base: artist.points.clone(),
            alt: artist.alt_points.clone(),
            color: Srgba8 {
                r: (artist.color[0] * 255.0).round() as u8,
                g: (artist.color[1] * 255.0).round() as u8,
                b: (artist.color[2] * 255.0).round() as u8,
                a: 255,
            },
            cap,
            join,
            miter_limit: artist.miter_limit as f32,
            dash,
            clip,
        });
    }

    let appearance_of = |model: &Model| LineAppearance {
        cap: model.cap,
        join: model.join,
        miter_limit: model.miter_limit,
    };
    let background = Background {
        color: Srgba8 {
            r: workload.frame.background[0],
            g: workload.frame.background[1],
            b: workload.frame.background[2],
            a: workload.frame.background[3],
        },
    };

    if let Some(path) = args.verify {
        let requests = build_requests(&models, view, &appearance_of);
        let slots = build_slots(&models);
        let layers = build_layers(&models, workload.alpha as f32);
        render_once(&mut renderer, args.arm, &requests, &slots, &layers, background)?;
        renderer.wait_for_last_draw(WAIT_TIMEOUT)?;
        let image = read_image(&mut renderer, args.arm)?;
        fs::write(&path, &image.rgba)?;
        let sidecar = path.with_extension("image.json");
        fs::write(
            &sidecar,
            serde_json::to_vec_pretty(&json!({
                "workload": workload.id,
                "arm": args.arm.label(),
                "width": image.width,
                "height": image.height,
                "rgba_bytes": image.rgba.len(),
                "semantic": workload.semantic,
                "mode": "straight",
                "stats": counters(&renderer, args.arm),
            }))?,
        )?;
        return Ok(());
    }

    let slots = build_slots(&models);
    let layers = build_layers(&models, workload.alpha as f32);
    let mut samples = Vec::with_capacity(workload.measured_frames);
    let mut frames = Vec::with_capacity(workload.measured_frames);
    let mut alternate = false;
    let total_frames = workload.warmup_frames + workload.measured_frames;
    let mut status = "ok";
    let mut reject_reason: Option<String> = None;
    for index in 0..total_frames {
        let measured = index >= workload.warmup_frames;
        let state_hash = state_hash(&models, workload.mode == "update" && alternate);
        let frame_started = Instant::now();
        let mut updates = 0usize;
        if workload.mode == "update" {
            for model in &mut models {
                let points = if alternate {
                    model.alt.clone()
                } else {
                    model.base.clone()
                };
                model.line.commit(
                    LineUpdate::new(model.line.revisions().commit)
                        .with_data(LineData::from_points(points)),
                )?;
                updates += 1;
            }
        }
        let update_ns = frame_started.elapsed().as_nanos() as u64;
        let requests = build_requests(&models, view, &appearance_of);
        let draw_started = Instant::now();
        let outcome = render_once(
            &mut renderer,
            args.arm,
            &requests,
            &slots,
            &layers,
            background,
        );
        let draw_ns = draw_started.elapsed().as_nanos() as u64;
        let wait_started = Instant::now();
        let waited = outcome
            .map_err(|error| -> Box<dyn std::error::Error> { error })
            .and_then(|()| {
                renderer
                    .wait_for_last_draw(WAIT_TIMEOUT)
                    .map_err(|error| -> Box<dyn std::error::Error> { Box::new(error) })
            });
        let wait_ns = wait_started.elapsed().as_nanos() as u64;
        let total_ns = frame_started.elapsed().as_nanos() as u64;
        if let Err(error) = waited {
            status = "rejected";
            reject_reason = Some(error.to_string());
            break;
        }
        if measured {
            samples.push(total_ns);
            let stats = counters(&renderer, args.arm);
            frames.push(json!({
                "index": index,
                "measured": true,
                "updates": updates,
                "update_ns": update_ns,
                "draw_ns": draw_ns,
                "wait_ns": wait_ns,
                "total_ns": total_ns,
                "state_hash": state_hash,
                "stats": stats,
            }));
        }
        alternate = !alternate;
    }

    let last_stats = counters(&renderer, args.arm);
    let path = path_label(&renderer, args.arm);
    let record = json!({
        "schema": RESULT_SCHEMA,
        "producer": "product",
        "producer_version": args.producer_version,
        "run_id": args.run_id,
        "arm": args.arm.label(),
        "resource_mode": args.arm.resource_mode(),
        "requested_strategy": args.arm.requested_strategy(),
        "workload": workload.id,
        "workload_sha256": sha256_hex(&bytes),
        "scenario": workload.scenario,
        "semantic": workload.semantic,
        "mode": workload.mode,
        "status": status,
        "reject_reason": reject_reason,
        "path": path,
        "artists": workload.artists.len(),
        "points_per_line": workload.artists.first().map_or(0, |artist| artist.points.len()),
        "alpha": workload.alpha,
        "frame": {
            "width": workload.frame.width,
            "height": workload.frame.height,
            "dpi": workload.frame.dpi,
            "sample_count": workload.frame.sample_count,
            "background": workload.frame.background,
        },
        "warmup_frames": workload.warmup_frames,
        "measured_frames": workload.measured_frames,
        "samples_ns": samples,
        "frames": frames,
        "counters": last_stats,
        "identity": {
            "adapter": info.adapter,
            "backend": info.backend,
            "device_type": info.device_type,
            "driver": info.driver,
            "driver_info": info.driver_info,
            "sample_count": info.sample_count,
            "antialiasing": info.antialiasing,
        },
        "peak_rss_bytes": memory::peak_rss_bytes(),
        "notes": [],
    });
    fs::write(&args.output, serde_json::to_vec_pretty(&record)?)?;
    Ok(())
}

/// The only place that selects the renderer's resource mode. Storage is a
/// constructor field, so this must run before the first frame.
///
/// Without `--features arena` an arena arm fails on purpose: a silent fallback
/// to the independent path would report arena numbers for a non-arena renderer.
fn build_renderer(
    config: RendererConfig,
    arm: Arm,
) -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
    #[cfg(not(feature = "arena"))]
    if arm.resource_mode() == "arena" {
        return Err(format!(
            "arm `{}` needs a build with --features arena",
            arm.label()
        )
        .into());
    }
    #[cfg(feature = "arena")]
    let config = if arm.resource_mode() == "arena" {
        RendererConfig {
            storage: StorageStrategy::SharedArena,
            ..config
        }
    } else {
        config
    };
    Ok(OffscreenRenderer::new(config)?)
}

/// The only place that selects a product strategy. Add the missing arms here
/// once A publishes the policy API.
fn render_once(
    renderer: &mut OffscreenRenderer,
    arm: Arm,
    requests: &[LineRenderRequest<'_>],
    slots: &[FrameSlot],
    layers: &[LayerPaint],
    background: Background,
) -> Result<(), Box<dyn std::error::Error>> {
    match arm {
        Arm::OldTransparentIndependent => {
            renderer.draw_frame_composite(requests, &[], slots, layers, background)?;
        }
        // Resource mode is a constructor concern (`build_renderer`); the draw
        // path depends only on the strategy, so the arena arms share it.
        Arm::OpaqueIndependent | Arm::OpaqueArena => {
            renderer.draw_frame(requests)?;
        }
        Arm::DepthTransparentIndependent | Arm::DepthTransparentArena => {
            #[cfg(feature = "depth")]
            {
                depth_arm::draw(renderer, requests, slots, arm.label())?;
            }
            #[cfg(not(feature = "depth"))]
            {
                let _ = (requests, slots, layers, background);
                return Err(format!(
                    "arm `{}` needs a build with --features depth",
                    arm.label()
                )
                .into());
            }
        }
    }
    Ok(())
}

/// The only place that selects how the finished frame is read. The old
/// composite route exports the encoded scene; every resolved-MSAA route reads
/// the resolved target.
fn read_image(
    renderer: &mut OffscreenRenderer,
    arm: Arm,
) -> Result<RenderImage, Box<dyn std::error::Error>> {
    let image = match arm {
        Arm::OldTransparentIndependent => renderer.export_composite_scene()?,
        Arm::OpaqueIndependent | Arm::OpaqueArena => renderer.readback()?,
        Arm::DepthTransparentIndependent | Arm::DepthTransparentArena => {
            #[cfg(feature = "depth")]
            {
                depth_arm::read_image(renderer)?
            }
            #[cfg(not(feature = "depth"))]
            {
                return Err(format!(
                    "arm `{}` needs a build with --features depth",
                    arm.label()
                )
                .into());
            }
        }
    };
    Ok(image)
}

/// The ordered MSAA depth route. Compiled only when the driver is built with
/// `--features depth`, which forwards to the product's `experimental-depth`.
///
/// The forced route is deliberate: `OrderedMsaa` returns an error on an
/// unsupported frame instead of silently falling back, so a route mismatch is a
/// verification failure rather than a quietly different measurement.
#[cfg(feature = "depth")]
mod depth_arm {
    use matplotlib_gx_core::draw::frame::FrameSlot;
    use matplotlib_gx_core::render::{
        DepthFrameReport, LineRenderRequest, OffscreenRenderer, RenderImage, TransparentRoute,
        TransparentStrategy,
    };

    pub(super) fn draw(
        renderer: &mut OffscreenRenderer,
        requests: &[LineRenderRequest<'_>],
        slots: &[FrameSlot],
        arm: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        renderer.set_transparent_strategy(TransparentStrategy::OrderedMsaa);
        // The depth route reads color and alpha from the request style, so it
        // rejects any `LayerPaint` override. Passing the composite layers here
        // would turn every depth frame into a `LayerOverride` rejection.
        let result = renderer.draw_frame_transparent(requests, &[], slots, &[])?;
        if result.route != TransparentRoute::OrderedMsaa {
            return Err(format!(
                "arm `{arm}` forced OrderedMsaa but the frame took {}",
                result.route
            )
            .into());
        }
        if let Some(reason) = result.fallback {
            return Err(format!(
                "arm `{arm}` forced OrderedMsaa but the frame fell back: {reason:?}"
            )
            .into());
        }
        Ok(())
    }

    pub(super) fn report(renderer: &OffscreenRenderer) -> Option<DepthFrameReport> {
        renderer.last_depth_report()
    }

    /// The depth route writes its own resolve target, so the ordinary
    /// `readback()` would return the untouched sRGB target.
    pub(super) fn read_image(
        renderer: &OffscreenRenderer,
    ) -> Result<RenderImage, Box<dyn std::error::Error>> {
        Ok(renderer.readback_depth()?)
    }
}

fn build_requests<'a>(
    models: &'a [Model],
    view: LineView,
    appearance_of: &dyn Fn(&Model) -> LineAppearance,
) -> Vec<LineRenderRequest<'a>> {
    models
        .iter()
        .map(|model| LineRenderRequest {
            line: &model.line,
            view,
            appearance: appearance_of(model),
            dash: model.dash,
        })
        .collect()
}

fn build_slots(models: &[Model]) -> Vec<FrameSlot> {
    models
        .iter()
        .enumerate()
        .map(|(index, model)| FrameSlot {
            slot: index as u32,
            target: FrameTarget::Line(index as u32),
            zorder: model.zorder,
            insertion_index: model.insertion_index,
            clip: model.clip,
        })
        .collect()
}

fn build_layers(models: &[Model], alpha: f32) -> Vec<LayerPaint> {
    models
        .iter()
        .enumerate()
        .map(|(index, model)| LayerPaint {
            slot: index as u32,
            paint: Paint::Color(model.color),
            alpha: Some(alpha),
        })
        .collect()
}

fn state_hash(models: &[Model], alternate: bool) -> String {
    let mut hash = 0_u64;
    for model in models {
        let points = if alternate { &model.alt } else { &model.base };
        for point in points {
            for value in point {
                hash = hash
                    .wrapping_mul(0x0000_0100_0000_01b3)
                    .wrapping_add(u64::from((*value as f32).to_bits()));
            }
        }
    }
    format!("{hash:016x}")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finish_hex()
}

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    length: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buffer: [0; 64],
            buffered: 0,
            length: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        while !data.is_empty() {
            let take = (64 - self.buffered).min(data.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
            self.buffered += take;
            data = &data[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
    }

    fn finish_hex(mut self) -> String {
        let bit_length = self.length.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buffered != 56 {
            self.update(&[0]);
        }
        self.update(&bit_length.to_be_bytes());
        self.state.iter().map(|word| format!("{word:08x}")).collect()
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1,
            0x923f_82a4, 0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3,
            0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786,
            0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
            0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7, 0xc6e0_0bf3, 0xd5a7_9147,
            0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13,
            0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
            0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
            0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a,
            0x5b9c_ca4f, 0x682e_6ff3, 0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208,
            0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
        ];
        let mut w = [0_u32; 64];
        for (index, chunk) in block.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
}

fn path_label(renderer: &OffscreenRenderer, arm: Arm) -> &'static str {
    match arm {
        Arm::OldTransparentIndependent => match renderer.last_composite_report() {
            Some(report) if report.scene_passes > 1 => "sequential-fallback",
            Some(report) if report.coverage_targets > 1 => "multi-target-merged",
            Some(_) => "atlas",
            None => "rejected",
        },
        Arm::OpaqueIndependent | Arm::OpaqueArena => "opaque-single-pass",
        Arm::DepthTransparentIndependent | Arm::DepthTransparentArena => {
            #[cfg(feature = "depth")]
            {
                match depth_arm::report(renderer) {
                    Some(_) => "ordered-msaa",
                    None => "rejected",
                }
            }
            #[cfg(not(feature = "depth"))]
            {
                "awaiting-product-api"
            }
        }
    }
}

/// Depth-route counters, present only for the depth arm on a `depth` build.
fn depth_counters(renderer: &OffscreenRenderer, arm: Arm) -> Option<serde_json::Value> {
    match arm {
        Arm::DepthTransparentIndependent | Arm::DepthTransparentArena => {
            #[cfg(feature = "depth")]
            {
                depth_arm::report(renderer).map(|report| {
                    json!({
                        "color_passes": report.color_passes,
                        "resolves": report.resolves,
                        "submits": report.submits,
                        "line_draws": report.line_draws,
                        "curve_draws": report.curve_draws,
                        "slots_total": report.slots_total,
                        "slots_drawn": report.slots_drawn,
                        "z_min": report.z_min,
                        "z_max": report.z_max,
                        "planned_draws": report.planned_draws,
                        "upload_bytes": report.upload_bytes,
                        "buffer_creations": report.buffer_creations,
                        "compute_calls": report.compute_calls,
                        "target_bytes": report.target_bytes,
                        "rank_cap": report.rank_cap,
                        "present_passes": report.present_passes,
                    })
                })
            }
            #[cfg(not(feature = "depth"))]
            {
                let _ = renderer;
                None
            }
        }
        _ => None,
    }
}

fn counters(renderer: &OffscreenRenderer, arm: Arm) -> serde_json::Value {
    let composite = arm.semantic() == "transparent" && arm.requested_strategy() == "old-composite";
    let line = renderer.last_line_stats();
    let frame = renderer.last_frame_stats();
    let cpu = renderer.last_draw_cpu();
    let report: Option<FrameReport> = renderer.last_composite_report();
    let depth = depth_counters(renderer, arm);
    // Process-wide creation counters. Each driver invocation is one process, so
    // this is the total the workload created, including renderer construction.
    let process = counters::snapshot();
    let arena = renderer.arena_stats();
    json!({
        "arm": arm.label(),
        "resource_mode": arm.resource_mode(),
        "draws": if composite {
            report.map(|report| {
                u64::from(report.composite.coverage.draws)
                    + u64::from(report.composite.composite_draws)
            })
        } else if depth.is_some() {
            // The depth route reports its own draw count; `last_frame_stats`
            // stays empty because the depth frame never runs the opaque encoder.
            depth
                .as_ref()
                .and_then(|value| value.get("line_draws"))
                .and_then(serde_json::Value::as_u64)
                .map(|line_draws| {
                    line_draws
                        + depth
                            .as_ref()
                            .and_then(|value| value.get("curve_draws"))
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0)
                })
        } else {
            frame.map(|frame| frame.encoded.draws_emitted)
        },
        "compute_dispatches": frame.map(|frame| {
            frame.compute.curve_compute_calls + frame.compute.dash_compute_calls
        }),
        "render_passes": if composite {
            report.map(|report| report.scene_passes)
        } else {
            Some(1)
        },
        "compute_passes": frame.map(|frame| {
            frame.compute.curve_compute_calls + frame.compute.dash_compute_calls
        }),
        "resolves": if composite {
            report.map(|report| report.composite.coverage.resolves)
        } else {
            Some(1)
        },
        "submits": 1,
        "waits": 1,
        "upload_calls": line.map(|stats| stats.buffer_creations),
        "upload_bytes": line.map(|stats| {
            stats.point_upload_bytes
                + stats.run_id_upload_bytes
                + stats.uniform_upload_bytes
                + stats.dash_upload_bytes
                + stats.curve_command_upload_bytes
                + stats.curve_bound_upload_bytes
                + stats.curve_cap_upload_bytes
        }),
        "copy_commands": 0,
        "buffers": process.buffers_created,
        "bind_groups": process.bind_groups_created,
        "buffer_bytes": process.buffer_bytes_requested,
        "prepare_buffer_creations": line.map(|stats| stats.buffer_creations),
        "arena": arena.map(|stats| json!({
            "point_capacity": stats.point_capacity,
            "uniform_slots": stats.uniform_slots,
            "live_leases": stats.live_leases,
            "retired_ranges": stats.retired_ranges,
            "free_ranges": stats.free_ranges,
            "free_slots": stats.free_slots,
            "growths": stats.growths,
            "buffer_creations": stats.buffer_creations,
            "bind_group_creations": stats.bind_group_creations,
            "generation": stats.generation,
            "point_capacity_bytes": stats.point_capacity_bytes,
            "run_id_capacity_bytes": stats.run_id_capacity_bytes,
            "uniform_capacity_bytes": stats.uniform_capacity_bytes,
            "total_capacity_bytes": stats.total_capacity_bytes,
            "live_point_bytes": stats.live_point_bytes,
            "live_uniform_bytes": stats.live_uniform_bytes,
            "growth_copy_commands": stats.growth_copy_commands,
        })),
        "coverage_targets": report.map(|report| report.coverage_targets),
        "fallback": report.is_some_and(|report| report.scene_passes > 1),
        "depth": depth,
        "line_count": line.map(|stats| stats.line_count),
        "point_count": line.map(|stats| stats.point_count),
        "prepared_draws": line.map(|stats| stats.draw_calls),
        "data_point_scans": line.map(|stats| stats.data_point_scans),
        "encoded": frame.map(|frame| json!({
            "draws": frame.encoded.draws_emitted,
            "line_draws": frame.encoded.line_draws,
            "curve_draws": frame.encoded.curve_draws,
            "dash_draws": frame.encoded.dash_draws,
            "scissor_sets": frame.encoded.scissor_sets,
            "slots_total": frame.encoded.slots_total,
            "slots_drawn": frame.encoded.slots_drawn,
        })),
        "cpu_stages_ns": cpu.map(|cpu| json!({
            "pack": cpu.pack.as_nanos() as u64,
            "write": cpu.write.as_nanos() as u64,
            "submit": cpu.submit.as_nanos() as u64,
        })),
        "composite": report.map(|report| json!({
            "scene_passes": report.scene_passes,
            "scene_clears": report.scene_clears,
            "merged": report.merged_composite,
            "coverage_targets": report.coverage_targets,
            "uniform_slots_used": report.uniform_slots_used,
            "coverage_passes": report.composite.coverage.passes,
            "coverage_draws": report.composite.coverage.draws,
            "coverage_resolves": report.composite.coverage.resolves,
            "layers_drawn": report.composite.layers_drawn,
            "composite_passes": report.composite.composite_passes,
            "composite_draws": report.composite.composite_draws,
            "color_read_bytes": report.composite.color_read_bytes,
            "color_write_bytes": report.composite.color_write_bytes,
            "coverage_clear_bytes": report.composite.coverage.clear_bytes,
            "coverage_resolve_bytes": report.composite.coverage.resolve_write_bytes,
            "coverage_rebuilds": report.coverage_rebuilds,
            "binding_rebuilds": report.binding_rebuilds,
            "total_bytes_estimated": report.total_bytes_estimated(),
        })),
    })
}
