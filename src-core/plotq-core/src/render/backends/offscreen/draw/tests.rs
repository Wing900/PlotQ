use crate::model::{Line2D, LineData, LineId, LineStyle};
use crate::render::backends::upload_recovery;
use crate::render::core::diagnostics::completion::{ensure_wait_finished, map_poll_error};
use crate::render::primitives::stroke::{
    LineAppearance, LineCap, LineDash, LineJoin, LineRenderRequest, LineTargetInfo, LineView,
};
use crate::render::{Antialiasing, OffscreenRenderer, RenderError, RendererConfig};

#[test]
fn completion_accepts_only_finished_wait_statuses() {
    assert!(ensure_wait_finished(wgpu::PollStatus::QueueEmpty).is_ok());
    assert!(ensure_wait_finished(wgpu::PollStatus::WaitSucceeded).is_ok());
    assert!(matches!(
        ensure_wait_finished(wgpu::PollStatus::Poll),
        Err(RenderError::Poll(_))
    ));
}

#[test]
fn poll_timeout_is_a_typed_rendering_error() {
    assert!(matches!(
        map_poll_error(wgpu::PollError::Timeout),
        RenderError::Poll(_)
    ));
}

const DASH_TEST_WIDTH: u32 = 160;
const DASH_TEST_HEIGHT: u32 = 120;

fn dash_test_renderer() -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
    Ok(OffscreenRenderer::new(RendererConfig {
        width: DASH_TEST_WIDTH,
        height: DASH_TEST_HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?)
}

fn dash_test_line() -> Result<Line2D, Box<dyn std::error::Error>> {
    Ok(Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![[0.0, 5.0], [10.0, 5.0]]),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 4.0,
            visible: true,
        },
    )?)
}

fn dash_test_view() -> Result<LineView, Box<dyn std::error::Error>> {
    Ok(LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [f64::from(DASH_TEST_WIDTH), f64::from(DASH_TEST_HEIGHT)],
        100.0,
    )?)
}

fn dash_test_target() -> LineTargetInfo {
    LineTargetInfo {
        width: DASH_TEST_WIDTH,
        height: DASH_TEST_HEIGHT,
        sample_count: 4,
    }
}

fn dash_test_request<'a>(
    line: &'a Line2D,
    dash: LineDash,
) -> Result<LineRenderRequest<'a>, Box<dyn std::error::Error>> {
    Ok(LineRenderRequest {
        line,
        view: dash_test_view()?,
        appearance: LineAppearance {
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 4.0,
        },
        dash: Some(dash),
    })
}

fn dash_test_dash(
    pattern: &[f64],
    offset: f64,
    cap: LineCap,
) -> Result<LineDash, Box<dyn std::error::Error>> {
    Ok(LineDash::new(pattern, offset, cap, LineJoin::Miter, 4.0)?)
}

fn draw_prepared(
    renderer: &mut OffscreenRenderer,
    plan: &crate::render::primitives::stroke::LineFramePlan,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("PlotQ dash cache regression encoder"),
        });
    renderer.line.encode_compute(&mut encoder, plan)?;
    {
        let (view, resolve) = match renderer.multisampled.as_ref() {
            Some(multisampled) => (multisampled, Some(&renderer.resolved_view)),
            None => (&renderer.resolved_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ dash cache regression pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(renderer.background),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        renderer.line.encode(&mut pass, plan)?;
    }
    upload_recovery::submit_upload_recovery(&mut renderer.line, &renderer.device, &renderer.queue);
    let submission = renderer.queue.submit([encoder.finish()]);
    renderer.last_draw_submission = Some(submission);
    renderer.wait_for_last_draw(std::time::Duration::from_secs(10))?;
    Ok(renderer.readback()?.rgba)
}

fn draw_direct(
    renderer: &mut OffscreenRenderer,
    request: LineRenderRequest<'_>,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    renderer.draw_frame(&[request])?;
    renderer.wait_for_last_draw(std::time::Duration::from_secs(10))?;
    Ok(renderer.readback()?.rgba)
}

fn direct_image(line: &Line2D, dash: LineDash) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut renderer = dash_test_renderer()?;
    draw_direct(&mut renderer, dash_test_request(line, dash)?)
}

fn image_fingerprint(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn assert_image_matches(actual: &[u8], expected: &[u8], label: &str) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "{label}: byte length mismatch"
    );
    let differing = actual
        .iter()
        .zip(expected)
        .filter(|(left, right)| left != right)
        .count();
    assert_eq!(differing, 0, "{label}: images differ in {differing} bytes");
    let (pixels, remainder) = actual.as_chunks::<4>();
    assert!(
        remainder.is_empty(),
        "{label}: RGBA length is not divisible by 4"
    );
    let inked = pixels
        .iter()
        .filter(|pixel| pixel[0] < 240 || pixel[1] < 240 || pixel[2] < 240)
        .count();
    assert!(inked > 0, "{label}: both images are blank");
    println!(
        "{label}: bytes={} diff=0 inked={inked} fnv={:016x}",
        actual.len(),
        image_fingerprint(actual)
    );
}

fn prepare(
    renderer: &mut OffscreenRenderer,
    request: LineRenderRequest<'_>,
) -> Result<crate::render::primitives::stroke::LineFramePlan, Box<dyn std::error::Error>> {
    Ok(renderer.line.prepare_frame(
        &renderer.device,
        &renderer.queue,
        dash_test_target(),
        &[request],
    )?)
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn dash_two_prepares_before_first_encode_match_direct_draw()
-> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = dash_test_renderer()?;
    let line = dash_test_line()?;
    let dash = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
    let first = prepare(&mut renderer, dash_test_request(&line, dash)?)?;
    let second = prepare(&mut renderer, dash_test_request(&line, dash)?)?;
    drop(first);
    assert_eq!(second.stats().dash_tessellations, 1);
    assert_eq!(second.stats().dash_scan_points, 2);
    let actual = draw_prepared(&mut renderer, &second)?;
    let expected = direct_image(&line, dash)?;
    assert_image_matches(&actual, &expected, "double-prepare");
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn dash_a_b_a_offset_preserves_resident_draw() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = dash_test_renderer()?;
    let line = dash_test_line()?;
    let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
    let b = dash_test_dash(&[2.0, 2.0], 1.5, LineCap::Butt)?;
    let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
    let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
    drop(b_plan);
    let a_again = prepare(&mut renderer, dash_test_request(&line, a)?)?;
    assert_eq!(
        a_again.stats().dash_tessellations,
        0,
        "returning to resident A must not tessellate"
    );
    assert_eq!(a_again.stats().dash_scan_points, 0);
    let actual = draw_prepared(&mut renderer, &a_again)?;
    let expected = direct_image(&line, a)?;
    assert_image_matches(&actual, &expected, "A->B->A offset");
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn dash_a_b_a_pattern_preserves_resident_draw() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = dash_test_renderer()?;
    let line = dash_test_line()?;
    let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
    // A longer period has no larger vertex bound, so this exercises a
    // pattern/CPU-state change without forcing vertex growth.
    let b = dash_test_dash(&[4.0, 2.0], 0.0, LineCap::Butt)?;
    let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
    let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
    drop(b_plan);
    let a_again = prepare(&mut renderer, dash_test_request(&line, a)?)?;
    assert_eq!(
        a_again.stats().dash_tessellations,
        0,
        "returning to resident A must not tessellate after pattern B"
    );
    let actual = draw_prepared(&mut renderer, &a_again)?;
    let expected = direct_image(&line, a)?;
    assert_image_matches(&actual, &expected, "A->B->A pattern");
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn dash_a_b_a_cap_growth_match_direct_draw() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = dash_test_renderer()?;
    let line = dash_test_line()?;
    let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
    let b = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Round)?;
    let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
    let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
    assert!(
        b_plan.stats().buffer_creations > 0,
        "cap change should grow the vertex buffer"
    );
    drop(b_plan);
    let a_again = prepare(&mut renderer, dash_test_request(&line, a)?)?;
    assert!(
        a_again.stats().dash_tessellations >= 1,
        "growth invalidation requires A tessellation"
    );
    let actual = draw_prepared(&mut renderer, &a_again)?;
    let expected = direct_image(&line, a)?;
    assert_image_matches(&actual, &expected, "A->B->A cap-growth");
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn dash_a_b_c_pattern_and_cap_match_direct_draw() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = dash_test_renderer()?;
    let line = dash_test_line()?;
    let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
    let b = dash_test_dash(&[3.0, 1.0], 1.0, LineCap::Butt)?;
    let c = dash_test_dash(&[3.0, 1.0], 0.5, LineCap::Round)?;
    let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
    let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
    drop(b_plan);
    let c_plan = prepare(&mut renderer, dash_test_request(&line, c)?)?;
    assert!(c_plan.stats().dash_tessellations >= 1);
    let actual = draw_prepared(&mut renderer, &c_plan)?;
    let expected = direct_image(&line, c)?;
    assert_image_matches(&actual, &expected, "A->B->C");
    Ok(())
}
