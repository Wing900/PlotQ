//! Ordered MSAA depth route product contract. Compilation requires
//! `--features experimental-depth`.
//!
//! The cases marked `ignore` need a DX12 hardware adapter. They render a real
//! frame and read the route's own resolve target back, so a run covers the
//! depth pipelines, the encoded premultiplied blend and the per-artist depth
//! assignment.

use std::time::Duration;

#[path = "scheduling/product_regressions.rs"]
mod product_regressions;

use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::{
    Antialiasing, DepthUnsupported, LineRenderRequest, LineView, OffscreenRenderer, RenderError,
    RendererConfig, StorageStrategy,
};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;

fn renderer() -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
    Ok(OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        storage: StorageStrategy::PerLine,
        ..RendererConfig::default()
    })?)
}

fn view() -> Result<LineView, Box<dyn std::error::Error>> {
    Ok(LineView::from_ranges(
        [0.0, f64::from(WIDTH)],
        [0.0, f64::from(HEIGHT)],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        100.0,
    )?)
}

fn line(
    id: u64,
    points: &[[f64; 2]],
    color: [f32; 4],
) -> Result<Line2D, Box<dyn std::error::Error>> {
    Ok(Line2D::new(
        LineId::new(id),
        LineData::from_points(points.to_vec()),
        LineStyle {
            color,
            width_points: 8.0,
            visible: true,
        },
    )?)
}

fn slots(line_count: u32) -> Vec<FrameSlot> {
    (0..line_count)
        .map(|index| FrameSlot {
            slot: index,
            target: FrameTarget::Line(index),
            zorder: index as f64,
            insertion_index: u64::from(index),
            clip: None,
        })
        .collect()
}

fn pixel(rgba: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * WIDTH + x) * 4) as usize;
    [
        rgba[offset],
        rgba[offset + 1],
        rgba[offset + 2],
        rgba[offset + 3],
    ]
}

fn assert_near(actual: [u8; 4], expected: [u8; 4], tolerance: i32, label: &str) {
    let close = actual
        .iter()
        .zip(expected)
        .all(|(&left, right)| (i32::from(left) - i32::from(right)).abs() <= tolerance);
    assert!(
        close,
        "{label}: got {actual:?}, expected {expected:?} +-{tolerance}"
    );
}

#[test]
fn dash_and_slot_count_are_rejected_before_any_gpu_work() -> Result<(), Box<dyn std::error::Error>>
{
    let renderer = renderer()?;
    let horizontal = line(1, &[[10.0, 60.0], [150.0, 60.0]], [1.0, 0.0, 0.0, 0.5])?;
    let request = LineRenderRequest {
        line: &horizontal,
        view: view()?,
        appearance: Default::default(),
        dash: None,
    };
    assert_eq!(
        renderer.depth_capability(&[request], &[], &slots(1)),
        Ok(())
    );
    assert_eq!(
        renderer.depth_capability(&[request], &[], &[]),
        Err(DepthUnsupported::SlotCount {
            expected: 1,
            actual: 0
        })
    );
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn painter_order_blends_two_translucent_lines_once() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = renderer()?;
    let horizontal = line(1, &[[10.0, 60.0], [150.0, 60.0]], [1.0, 0.0, 0.0, 0.5])?;
    let vertical = line(2, &[[80.0, 10.0], [80.0, 110.0]], [0.0, 0.0, 1.0, 0.5])?;
    let requests = [
        LineRenderRequest {
            line: &horizontal,
            view: view()?,
            appearance: Default::default(),
            dash: None,
        },
        LineRenderRequest {
            line: &vertical,
            view: view()?,
            appearance: Default::default(),
            dash: None,
        },
    ];
    let report = renderer.draw_frame_depth(&requests, &[], &slots(2))?;
    renderer.wait_for_last_draw(Duration::from_secs(10))?;
    assert_eq!(report.color_passes, 1);
    assert_eq!(report.resolves, 1);
    assert_eq!(report.submits, 1);
    assert_eq!(report.present_passes, 0);
    assert_eq!(report.slots_total, 2);
    assert_eq!(report.slots_drawn, 2);
    assert!(report.line_draws > 0, "{report:?}");
    assert_eq!(
        report.target_bytes,
        u64::from(WIDTH) * u64::from(HEIGHT) * 36
    );
    assert!(report.z_min < report.z_max, "{report:?}");

    let image = renderer.readback_depth()?;
    assert_eq!(image.width, WIDTH);
    assert_eq!(image.height, HEIGHT);
    assert_eq!(image.rgba.len(), (WIDTH * HEIGHT * 4) as usize);
    // Row 0 is the top row; the horizontal line sits on the middle row.
    assert_near(
        pixel(&image.rgba, 5, 5),
        [255, 255, 255, 255],
        1,
        "background",
    );
    assert_near(
        pixel(&image.rgba, 20, 60),
        [255, 128, 128, 255],
        3,
        "red over white",
    );
    assert_near(
        pixel(&image.rgba, 80, 60),
        [128, 64, 191, 255],
        4,
        "blue over red over white",
    );
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn unsupported_frame_publishes_no_report_and_keeps_the_route_usable()
-> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = renderer()?;
    let line_a = line(1, &[[10.0, 60.0], [150.0, 60.0]], [1.0, 0.0, 0.0, 0.5])?;
    let request = LineRenderRequest {
        line: &line_a,
        view: view()?,
        appearance: Default::default(),
        dash: None,
    };
    let refused = renderer.draw_frame_depth(&[request], &[], &[]);
    assert!(
        matches!(
            refused,
            Err(RenderError::DepthUnsupported(
                DepthUnsupported::SlotCount { .. }
            ))
        ),
        "{refused:?}"
    );
    assert!(renderer.last_depth_report().is_none());
    assert!(matches!(
        renderer.readback_depth(),
        Err(RenderError::NoDepthFrame)
    ));
    Ok(())
}

#[cfg(feature = "experimental-composite")]
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn auto_picks_the_depth_route_for_a_supported_frame() -> Result<(), Box<dyn std::error::Error>> {
    use matplotlib_gx_core::render::{TransparentRoute, TransparentStrategy};

    let mut renderer = renderer()?;
    renderer.set_transparent_strategy(TransparentStrategy::Auto);
    let horizontal = line(1, &[[10.0, 60.0], [150.0, 60.0]], [1.0, 0.0, 0.0, 0.5])?;
    let request = LineRenderRequest {
        line: &horizontal,
        view: view()?,
        appearance: Default::default(),
        dash: None,
    };
    assert_eq!(renderer.transparent_strategy(), TransparentStrategy::Auto);
    let result = renderer.draw_frame_transparent(&[request], &[], &slots(1), &[])?;
    assert_eq!(result.route, TransparentRoute::OrderedMsaa);
    assert!(result.fallback.is_none());
    assert!(result.depth_report.is_some());
    assert!(result.composite_report.is_none());
    assert!(renderer.last_depth_report().is_some());
    Ok(())
}

#[cfg(feature = "experimental-composite")]
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn auto_keeps_a_dash_frame_on_composite_and_reports_the_reason()
-> Result<(), Box<dyn std::error::Error>> {
    use matplotlib_gx_core::render::TransparentStrategy;
    use matplotlib_gx_core::render::composite::{LayerPaint, Paint, Srgba8};
    use matplotlib_gx_core::render::line::{LineCap, LineDash, LineJoin};

    let mut renderer = renderer()?;
    renderer.set_transparent_strategy(TransparentStrategy::Auto);
    let dashed = line(1, &[[10.0, 60.0], [150.0, 60.0]], [1.0, 0.0, 0.0, 0.5])?;
    let dash = LineDash::new(&[4.0, 4.0], 0.0, LineCap::Butt, LineJoin::Miter, 4.0)?;
    let request = LineRenderRequest {
        line: &dashed,
        view: view()?,
        appearance: Default::default(),
        dash: Some(dash),
    };
    let layers = [LayerPaint {
        slot: 0,
        paint: Paint::Color(Srgba8 {
            r: 255,
            g: 0,
            b: 0,
            a: 255,
        }),
        alpha: None,
    }];
    let result = renderer.draw_frame_transparent(&[request], &[], &slots(1), &layers)?;
    assert_eq!(
        result.route,
        matplotlib_gx_core::render::TransparentRoute::Composite
    );
    assert!(matches!(
        result.fallback,
        Some(DepthUnsupported::Dash { slot: 0 })
    ));
    assert!(result.composite_report.is_some());
    assert!(result.depth_report.is_none());
    Ok(())
}

fn arena_renderer() -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
    Ok(OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        storage: StorageStrategy::SharedArena,
        ..RendererConfig::default()
    })?)
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn arena_and_independent_opaque_frames_match_exactly() -> Result<(), Box<dyn std::error::Error>> {
    let mut independent = renderer()?;
    let mut arena = arena_renderer()?;
    assert!(!independent.uses_arena());
    assert!(arena.uses_arena());
    let first = line(
        1,
        &[[10.0, 20.0], [70.0, 90.0], [150.0, 40.0]],
        [1.0, 0.0, 0.0, 1.0],
    )?;
    let second = line(2, &[[20.0, 100.0], [140.0, 10.0]], [0.0, 0.0, 1.0, 1.0])?;
    let requests = [
        LineRenderRequest {
            line: &first,
            view: view()?,
            appearance: Default::default(),
            dash: None,
        },
        LineRenderRequest {
            line: &second,
            view: view()?,
            appearance: Default::default(),
            dash: None,
        },
    ];
    independent.draw_frame(&requests)?;
    independent.wait_for_last_draw(Duration::from_secs(10))?;
    let expected = independent.readback()?;
    arena.draw_frame(&requests)?;
    arena.wait_for_last_draw(Duration::from_secs(10))?;
    let actual = arena.readback()?;
    assert_eq!(actual.rgba, expected.rgba);
    let stats = arena
        .arena_stats()
        .ok_or("arena renderer published no stats")?;
    assert_eq!(stats.live_leases, 2);
    assert!(stats.uniform_slots >= 2, "{stats:?}");
    assert_eq!(stats.free_slots, 0);
    assert!(stats.point_capacity_bytes >= 3 * 8, "{stats:?}");
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn arena_depth_route_matches_the_independent_route() -> Result<(), Box<dyn std::error::Error>> {
    let mut independent = renderer()?;
    let mut arena = arena_renderer()?;
    let horizontal = line(1, &[[10.0, 60.0], [150.0, 60.0]], [1.0, 0.0, 0.0, 0.5])?;
    let vertical = line(2, &[[80.0, 10.0], [80.0, 110.0]], [0.0, 0.0, 1.0, 0.5])?;
    let requests = [
        LineRenderRequest {
            line: &horizontal,
            view: view()?,
            appearance: Default::default(),
            dash: None,
        },
        LineRenderRequest {
            line: &vertical,
            view: view()?,
            appearance: Default::default(),
            dash: None,
        },
    ];
    independent.draw_frame_depth(&requests, &[], &slots(2))?;
    independent.wait_for_last_draw(Duration::from_secs(10))?;
    let expected = independent.readback_depth()?;
    let report = arena.draw_frame_depth(&requests, &[], &slots(2))?;
    arena.wait_for_last_draw(Duration::from_secs(10))?;
    let actual = arena.readback_depth()?;
    assert_eq!(actual.rgba, expected.rgba);
    assert_eq!(report.slots_drawn, 2);
    assert_eq!(arena.arena_stats().map(|stats| stats.live_leases), Some(2));
    Ok(())
}
