//! C04 transparent frame executor contract harness.
//!
//! This binary is device-free by default. `--contract`, `--export` and
//! `--present` exercise the pure schedule, the storage-protocol conversion and
//! the window presentation contract. `--run` performs the explicit device run:
//! it creates the adapter, draws transparent composite frames, exports the
//! encoded scene and prints the state checks. `--contract` and friends remain
//! runnable without a device.
//!
//! The public wiring now lives in the core crate behind `experimental-composite`
//! (`OffscreenRenderer::draw_frame_composite`, `export_composite_scene` and
//! `SurfaceRenderer::draw_frame_composite`). Running it still needs an explicit
//! integration-owner authorization; see `tmp/c04-finish/integration-ds/`.

use std::error::Error;

use matplotlib_gx_core::draw::clip::{ClipOutcome, ClipTarget};
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::composite::{
    ArtistLayer, Background, CompositePlan, CoverageGeometry, FrameSchedule, GeometryKind,
    LayerPaint, Paint, SceneExportMode, SlotGeometry, Srgba8, export_straight_rgba,
    present_supported, ring_capacity_for,
};
use matplotlib_gx_core::render::coverage::{CoverageError, CoveragePipelines};
use matplotlib_gx_core::render::primitives::stroke::{
    LineAppearance, LineCap, LineDash, LineJoin, LineRenderRequest, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

const RED: Srgba8 = Srgba8 {
    r: 214,
    g: 39,
    b: 40,
    a: 255,
};
const BLUE: Srgba8 = Srgba8 {
    r: 31,
    g: 119,
    b: 180,
    a: 255,
};

struct PreviewGeometry {
    draws: u32,
}

impl CoverageGeometry for PreviewGeometry {
    fn encode_coverage(
        &self,
        _pass: &mut wgpu::RenderPass<'_>,
        _pipelines: &CoveragePipelines,
    ) -> Result<u32, CoverageError> {
        Ok(self.draws)
    }
}

fn layer(slot: u32, color: Srgba8, alpha: Option<f32>, kind: GeometryKind) -> ArtistLayer {
    ArtistLayer {
        slot,
        paint: Paint::Color(color),
        alpha,
        geometry: kind,
    }
}

fn contract() -> Result<(), Box<dyn Error>> {
    let target = ClipTarget::new(96, 64)?;
    let mut plan = CompositePlan::new(Background::WHITE);
    plan.push(
        layer(11, RED, None, GeometryKind::Line),
        ClipOutcome::Unclipped,
    )?;
    plan.push(
        layer(4, BLUE, Some(0.5), GeometryKind::Curve),
        ClipOutcome::Unclipped,
    )?;
    plan.push(
        layer(8, RED, Some(0.0), GeometryKind::Dash),
        ClipOutcome::Unclipped,
    )?;
    let order = plan
        .entries()
        .iter()
        .map(|entry| entry.layer.slot)
        .collect::<Vec<_>>();
    let solid = PreviewGeometry { draws: 4 };
    let curve = PreviewGeometry { draws: 2 };
    let sources = [
        Some(SlotGeometry {
            slot: 11,
            kind: GeometryKind::Line,
            planned_draws: 4,
            encoder: &solid,
        }),
        Some(SlotGeometry {
            slot: 4,
            kind: GeometryKind::Curve,
            planned_draws: 2,
            encoder: &curve,
        }),
        None,
    ];
    let schedule = FrameSchedule::plan(&order, &plan, &sources, target)?;
    let spec = matplotlib_gx_core::render::coverage::CoverageTargetSpec::new(
        96,
        64,
        4,
        matplotlib_gx_core::render::coverage::CoverageFormat::R8Unorm,
    )?;
    let stats = schedule.stats(spec);

    println!("frame order: {order:?}");
    println!("needs composite route: {}", plan.needs_composite_route());
    println!(
        "drawn slots: {:?}",
        schedule
            .layers()
            .iter()
            .map(|layer| layer.slot)
            .collect::<Vec<_>>()
    );
    println!(
        "uniform slots: {:?}",
        schedule
            .layers()
            .iter()
            .map(|layer| layer.uniform_slot)
            .collect::<Vec<_>>()
    );
    println!(
        "resolved alphas: {:?}",
        schedule
            .layers()
            .iter()
            .map(|layer| layer.source_alpha)
            .collect::<Vec<_>>()
    );
    println!(
        "skipped zero-alpha={} empty-clip={}",
        schedule.skipped_zero_alpha(),
        schedule.skipped_empty_clip()
    );
    println!("scene clears: {}", schedule.scene_clears());
    println!(
        "scene clear bytes (arithmetic): {}",
        schedule.scene_clear_bytes(target)
    );
    println!("planned coverage draws: {}", stats.coverage.draws);
    println!("composite passes: {}", stats.composite_passes);
    println!("ring capacity for 2 layers: {}", ring_capacity_for(2)?);
    Ok(())
}

fn export() -> Result<(), Box<dyn Error>> {
    let straight = Srgba8 {
        r: 200,
        g: 100,
        b: 50,
        a: 64,
    };
    let stored = straight.premultiplied(straight.alpha());
    let image = [stored.r, stored.g, stored.b, stored.a];
    let exported = export_straight_rgba(
        1,
        1,
        &image,
        SceneExportMode::TransparentPremultipliedEncoded,
    )?;
    println!(
        "transparent export: stored={} straight={}",
        stored.a, exported[3]
    );
    let zero = export_straight_rgba(
        1,
        1,
        &[0, 0, 0, 0],
        SceneExportMode::TransparentPremultipliedEncoded,
    )?;
    println!("alpha 0 export: {zero:?}");
    Ok(())
}

fn present() -> Result<(), Box<dyn Error>> {
    for (name, background, format) in [
        (
            "opaque/rgba8unorm-srgb",
            Background::WHITE,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ),
        (
            "transparent/rgba8unorm-srgb",
            Background::TRANSPARENT,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        ),
        (
            "opaque/rgba8unorm",
            Background::WHITE,
            wgpu::TextureFormat::Rgba8Unorm,
        ),
    ] {
        match present_supported(background, format) {
            Ok(()) => println!("{name}: allowed"),
            Err(error) => println!("{name}: {error}"),
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        None | Some("--contract") => contract(),
        Some("--export") => export(),
        Some("--present") => present(),
        Some("--run") => run(),
        Some(other) => {
            eprintln!("unknown argument {other}; use --contract, --export, --present or --run");
            std::process::exit(2);
        }
    }
}

fn slot(id: u32, target: FrameTarget) -> FrameSlot {
    FrameSlot {
        slot: id,
        target,
        zorder: 0.0,
        insertion_index: u64::from(id),
        clip: None,
    }
}

fn line(id: u64, points: &[[f64; 2]], width: f64) -> Result<Line2D, Box<dyn Error>> {
    Ok(Line2D::new(
        LineId::new(id),
        LineData::from_points(points.to_vec()),
        LineStyle {
            color: [31.0 / 255.0, 119.0 / 255.0, 180.0 / 255.0, 1.0],
            width_points: width,
            visible: true,
        },
    )?)
}

fn view(width: f64, height: f64) -> Result<LineView, Box<dyn Error>> {
    Ok(LineView::from_ranges(
        [0.0, width],
        [0.0, height],
        [width, height],
        100.0,
    )?)
}

fn describe<T, E: std::fmt::Display>(result: Result<T, E>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(error) => error.to_string(),
    }
}

fn describe_image<E: std::fmt::Display>(
    result: Result<matplotlib_gx_core::render::RenderImage, E>,
) -> String {
    match result {
        Ok(image) => format!("{}x{}", image.width, image.height),
        Err(error) => error.to_string(),
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 160,
        height: 120,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let info = renderer.info();
    println!(
        "device adapter={:?} backend={} device_type={} driver={:?} samples={} format={}",
        info.adapter, info.backend, info.device_type, info.driver, info.sample_count, info.format
    );
    println!(
        "export_before_draw={}",
        describe(renderer.export_composite_scene())
    );

    let translucent = line(1, &[[20.0, 20.0], [140.0, 100.0]], 6.0)?;
    let dash = LineDash::new(&[6.0, 3.0], 0.0, LineCap::Round, LineJoin::Round, 4.0)?;
    let translucent_request = LineRenderRequest {
        line: &translucent,
        view: view(160.0, 120.0)?,
        appearance: LineAppearance::default(),
        dash: Some(dash),
    };
    let translucent_layer = LayerPaint {
        slot: 0,
        paint: Paint::Color(Srgba8 {
            r: 31,
            g: 119,
            b: 180,
            a: 255,
        }),
        alpha: Some(0.5),
    };
    let report = renderer.draw_frame_composite(
        &[translucent_request],
        &[],
        &[slot(0, FrameTarget::Line(0))],
        &[translucent_layer],
        Background::WHITE,
    )?;
    let image = renderer.export_composite_scene()?;
    println!(
        "translucent_dash export={}x{} bytes={} scene_passes={} coverage_draws={} max_alpha={}",
        image.width,
        image.height,
        image.rgba.len(),
        report.scene_passes,
        report.planned_coverage_draws,
        image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[3])
            .max()
            .unwrap_or(0)
    );

    let invisible = line(2, &[[10.0, 60.0], [150.0, 60.0]], 16.0)?;
    let invisible_request = LineRenderRequest {
        line: &invisible,
        view: view(160.0, 120.0)?,
        appearance: LineAppearance::default(),
        dash: None,
    };
    let invisible_layer = LayerPaint {
        slot: 0,
        paint: Paint::Color(Srgba8 {
            r: 214,
            g: 39,
            b: 40,
            a: 255,
        }),
        alpha: Some(0.0),
    };
    let zero_report = renderer.draw_frame_composite(
        &[invisible_request],
        &[],
        &[slot(0, FrameTarget::Line(0))],
        &[invisible_layer],
        Background::WHITE,
    )?;
    let zero_image = renderer.export_composite_scene()?;
    let non_white = zero_image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] != 255 || pixel[1] != 255 || pixel[2] != 255)
        .count();
    println!(
        "alpha_zero export={}x{} non_white={} skipped_zero_alpha={} scene_passes={}",
        zero_image.width,
        zero_image.height,
        non_white,
        zero_report.skipped_zero_alpha,
        zero_report.scene_passes
    );

    let mut transparent = OffscreenRenderer::new(RendererConfig {
        width: 64,
        height: 48,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let half = line(3, &[[6.0, 12.0], [58.0, 12.0]], 8.0)?;
    let half_request = LineRenderRequest {
        line: &half,
        view: view(64.0, 48.0)?,
        appearance: LineAppearance::default(),
        dash: None,
    };
    let half_layer = LayerPaint {
        slot: 0,
        paint: Paint::Color(Srgba8 {
            r: 214,
            g: 39,
            b: 40,
            a: 255,
        }),
        alpha: Some(0.5),
    };
    transparent.draw_frame_composite(
        &[half_request],
        &[],
        &[slot(0, FrameTarget::Line(0))],
        &[half_layer],
        Background::TRANSPARENT,
    )?;
    let transparent_image = transparent.export_composite_scene()?;
    let max_alpha = transparent_image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .max()
        .unwrap_or(0);
    let zero_alpha = transparent_image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[3] == 0)
        .count();
    println!(
        "transparent_background export={}x{} max_alpha={} alpha_zero_pixels={}",
        transparent_image.width, transparent_image.height, max_alpha, zero_alpha
    );

    let mut resized = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 96,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let resized_line = line(4, &[[10.0, 20.0], [118.0, 80.0]], 5.0)?;
    let resized_request = LineRenderRequest {
        line: &resized_line,
        view: view(128.0, 96.0)?,
        appearance: LineAppearance::default(),
        dash: None,
    };
    resized.draw_frame_composite(
        &[resized_request],
        &[],
        &[slot(0, FrameTarget::Line(0))],
        &[LayerPaint {
            slot: 0,
            paint: Paint::Color(Srgba8 {
                r: 44,
                g: 160,
                b: 44,
                a: 255,
            }),
            alpha: None,
        }],
        Background::WHITE,
    )?;
    println!(
        "renderer_replaced export={}",
        describe_image(resized.export_composite_scene())
    );
    Ok(())
}
