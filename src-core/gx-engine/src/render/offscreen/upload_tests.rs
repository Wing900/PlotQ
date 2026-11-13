//! GPU sequences for upload transaction identity and staging pool bounds.
//!
//! Every case is `#[ignore]` because it creates a DX12 device. Run them with
//! `--ignored` on hardware; the ordinary upload transaction and budget
//! regressions live in `render::upload::tests` and need no device.

use crate::model::{
    Line2D, LineData, LineId, LineStyle, LineUpdate, Path2D, PathCommand, PathData, PathId,
};
use crate::render::line::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineCap, LineDash, LineError,
    LineFramePlan, LineJoin, LineRenderRequest, LineTargetInfo, LineView,
};
use crate::render::upload::{MAX_SLOT_BYTES, MAX_SLOTS, MAX_TOTAL_BYTES};
use crate::render::{Antialiasing, OffscreenRenderer, RenderOptions};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;

fn renderer() -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
    Ok(OffscreenRenderer::new(RenderOptions {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
    })?)
}

fn target(renderer: &OffscreenRenderer) -> LineTargetInfo {
    LineTargetInfo {
        width: WIDTH,
        height: HEIGHT,
        sample_count: renderer.info.sample_count,
    }
}

fn view() -> Result<LineView, Box<dyn std::error::Error>> {
    Ok(LineView::from_ranges(
        [0.0, f64::from(WIDTH)],
        [0.0, f64::from(HEIGHT)],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        100.0,
    )?)
}

fn test_line(
    id: u64,
    points: &[[f64; 2]],
    width: f64,
    color: [f32; 4],
) -> Result<Line2D, Box<dyn std::error::Error>> {
    Ok(Line2D::new(
        LineId::new(id),
        LineData::from_points(points.to_vec()),
        LineStyle {
            color,
            width_points: width,
            visible: true,
        },
    )?)
}

/// One frame with a solid line, a dashed line and a cubic path, so the upload
/// arena receives line, dash and curve writes in one prepare call.
struct Scene {
    solid: Line2D,
    dashed: Line2D,
    curve: Path2D,
    dash: LineDash,
    view: LineView,
}

impl Scene {
    fn new(
        solid_points: &[[f64; 2]],
        pattern: &[f64],
        offset: f64,
        cubic: [[f64; 2]; 3],
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            solid: test_line(1, solid_points, 4.0, [0.84, 0.15, 0.16, 1.0])?,
            dashed: test_line(
                2,
                &[[16.0, 84.0], [144.0, 84.0]],
                5.0,
                [0.12, 0.47, 0.71, 1.0],
            )?,
            dash: LineDash::new(pattern, offset, LineCap::Round, LineJoin::Round, 4.0)?,
            curve: Path2D::new(
                PathId::new(3),
                PathData::new(vec![
                    PathCommand::MoveTo(cubic[0]),
                    PathCommand::CubicTo {
                        control1: cubic[1],
                        control2: cubic[2],
                        to: [144.0, 40.0],
                    },
                ])?,
                LineStyle {
                    color: [0.17, 0.63, 0.17, 1.0],
                    width_points: 4.0,
                    visible: true,
                },
            )?,
            view: view()?,
        })
    }

    fn line_requests(&self) -> [LineRenderRequest<'_>; 2] {
        [
            LineRenderRequest {
                line: &self.solid,
                view: self.view,
                appearance: LineAppearance::default(),
                dash: None,
            },
            LineRenderRequest {
                line: &self.dashed,
                view: self.view,
                appearance: LineAppearance::default(),
                dash: Some(self.dash),
            },
        ]
    }

    fn curve_requests(&self) -> [CurveRenderRequest<'_>; 1] {
        [CurveRenderRequest {
            path: &self.curve,
            view: self.view,
            appearance: LineAppearance::default(),
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        }]
    }
}

fn prepare(
    renderer: &mut OffscreenRenderer,
    scene: &Scene,
) -> Result<LineFramePlan, Box<dyn std::error::Error>> {
    let lines = scene.line_requests();
    let paths = scene.curve_requests();
    let frame_target = target(renderer);
    Ok(renderer.line.prepare_frame_with_paths(
        &renderer.device,
        &renderer.queue,
        frame_target,
        &lines,
        &paths,
    )?)
}

fn encode_submit(
    renderer: &mut OffscreenRenderer,
    plan: &LineFramePlan,
    commit: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut encoder = renderer
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("GX upload transaction test encoder"),
        });
    renderer.line.encode_compute_tracked(&mut encoder, plan)?;
    {
        let (view, resolve) = match renderer.multisampled.as_ref() {
            Some(multisampled) => (multisampled, Some(&renderer.resolved_view)),
            None => (&renderer.resolved_view, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("GX upload transaction test pass"),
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
    renderer.queue.submit([encoder.finish()]);
    if commit {
        renderer.line.commit_compute_validated(plan);
    }
    Ok(())
}

fn draw(renderer: &mut OffscreenRenderer, scene: &Scene) -> Result<(), Box<dyn std::error::Error>> {
    let lines = scene.line_requests();
    let paths = scene.curve_requests();
    renderer.draw_frame_with_paths(&lines, &paths)?;
    Ok(())
}

fn read(renderer: &mut OffscreenRenderer) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    Ok(renderer.readback()?.rgba)
}

fn inked(bytes: &[u8]) -> usize {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| pixel[0] != 255 || pixel[1] != 255 || pixel[2] != 255)
        .count()
}

fn hash(bytes: &[u8]) -> u64 {
    let mut value = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in bytes {
        value ^= u64::from(byte);
        value = value.wrapping_mul(0x0000_0100_0000_01b3);
    }
    value
}

fn diff(actual: &[u8], expected: &[u8]) -> usize {
    actual
        .iter()
        .zip(expected)
        .filter(|(left, right)| left != right)
        .count()
}

fn assert_same(actual: &[u8], expected: &[u8], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}: byte length");
    let differing = diff(actual, expected);
    println!(
        "{label}: hash actual {:016x} expected {:016x}, {differing} bytes differ",
        hash(actual),
        hash(expected)
    );
    assert_eq!(differing, 0, "{label}: {differing} bytes differ");
    assert!(inked(actual) > 0, "{label}: rendered frame is blank");
}

fn assert_upload_bounds(renderer: &OffscreenRenderer, label: &str) {
    let state = renderer.line.upload_state();
    assert!(
        state.budget.slots <= MAX_SLOTS,
        "{label}: {} slot records exceed {MAX_SLOTS}",
        state.budget.slots
    );
    assert!(
        state.budget.total_capacity <= MAX_TOTAL_BYTES,
        "{label}: {} bytes exceed {MAX_TOTAL_BYTES}",
        state.budget.total_capacity
    );
}

/// Late confirmation of an already submitted frame must not clear the next
/// frame's staged uploads. The delayed frame A is submitted first, B is
/// prepared, A is confirmed late, then B is encoded and submitted.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn upload_late_commit_of_previous_frame_matches_control() -> Result<(), Box<dyn std::error::Error>>
{
    let first = Scene::new(
        &[[16.0, 20.0], [144.0, 20.0]],
        &[6.0, 3.0],
        0.0,
        [[60.0, 10.0], [100.0, 70.0], [144.0, 70.0]],
    )?;
    let update = Scene::new(
        &[[16.0, 20.0], [96.0, 44.0]],
        &[4.0, 2.0],
        1.5,
        [[40.0, 60.0], [90.0, 10.0], [144.0, 30.0]],
    )?;

    let mut control = renderer()?;
    draw(&mut control, &first)?;
    draw(&mut control, &update)?;
    let expected = read(&mut control)?;
    println!("late-commit control: {} inked pixels", inked(&expected));

    let mut subject = renderer()?;
    let plan_a = prepare(&mut subject, &first)?;
    let token_a = plan_a.frame_id();
    encode_submit(&mut subject, &plan_a, false)?;
    assert_eq!(subject.line.upload_state().token, Some(token_a));

    let plan_b = prepare(&mut subject, &update)?;
    let token_b = plan_b.frame_id();
    assert_ne!(token_a, token_b);
    assert_eq!(subject.line.upload_state().token, Some(token_b));

    // A's confirmation arrives after B's writes were collected.
    subject.line.commit_compute(&plan_a)?;
    assert_eq!(
        subject.line.upload_state().token,
        Some(token_b),
        "late commit of A must leave B's transaction open"
    );

    encode_submit(&mut subject, &plan_b, true)?;
    assert_eq!(subject.line.upload_state().token, None);
    let actual = read(&mut subject)?;
    println!("late-commit subject: {} inked pixels", inked(&actual));
    assert_same(&actual, &expected, "late commit B");
    Ok(())
}

/// Repeated abandoned encoders must reach a fixed slot and capacity bound and
/// leave the next normal frame correct.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn upload_abort_storm_bounds_the_pool_and_recovers() -> Result<(), Box<dyn std::error::Error>> {
    let final_scene = Scene::new(
        &[[8.0, 30.0], [80.0, 90.0], [152.0, 30.0]],
        &[5.0, 3.0],
        0.5,
        [[30.0, 80.0], [70.0, 10.0], [130.0, 90.0]],
    )?;
    let mut control = renderer()?;
    draw(&mut control, &final_scene)?;
    let expected = read(&mut control)?;

    let mut subject = renderer()?;
    let mut line = test_line(11, &[[0.0, 60.0], [160.0, 60.0]], 3.0, [0.2, 0.2, 0.8, 1.0])?;
    let mut large_frames = 0_u32;
    for index in 0..64_u32 {
        let points: usize = if index % 16 == 15 { 300_000 } else { 8 };
        line.commit(LineUpdate::new(line.revisions().commit).with_data(storm_data(points)))?;
        let view = LineView::from_ranges(
            [0.0, (points.saturating_sub(1)) as f64],
            [-100.0, 100.0],
            [f64::from(WIDTH), f64::from(HEIGHT)],
            100.0,
        )?;
        let request = LineRenderRequest {
            line: &line,
            view,
            appearance: LineAppearance::default(),
            dash: None,
        };
        let frame_target = target(&subject);
        let plan = subject.line.prepare_frame(
            &subject.device,
            &subject.queue,
            frame_target,
            std::slice::from_ref(&request),
        )?;
        let mut encoder = subject
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX upload abort storm encoder"),
            });
        subject.line.encode_compute_tracked(&mut encoder, &plan)?;
        drop(encoder);
        subject.line.abort_compute(&plan)?;

        let state = subject.line.upload_state();
        assert_eq!(state.token, None, "abort must close the transaction");
        assert_upload_bounds(&subject, "abort storm");
        if points == 300_000 && state.budget.total_capacity >= 4 * 1024 * 1024 {
            large_frames += 1;
        }
        if state.budget.slots == MAX_SLOTS {
            println!(
                "abort storm {index}: slots {} capacity {} lost {} free {} submitted {} evictions {} fallbacks {} reissues {}",
                state.budget.slots,
                state.budget.total_capacity,
                state.budget.lost,
                state.budget.free,
                state.budget.submitted,
                state.budget.evictions,
                state.budget.fallbacks,
                state.budget.reissues,
            );
        }
    }

    let state = subject.line.upload_state();
    assert!(
        state.budget.evictions > 0,
        "the pool must release lost slots"
    );
    assert!(state.budget.reissues > 0, "abandoned frames must reissue");
    assert!(
        state.budget.reissues <= 64,
        "each abandoned transaction reissues at most once"
    );
    assert!(
        large_frames > 0,
        "a grown frame must own a slot of at least 4 MiB"
    );
    println!(
        "abort storm total: slots {} capacity {} lost {} free {} submitted {} evictions {} fallbacks {} reissues {} large {large_frames}",
        state.budget.slots,
        state.budget.total_capacity,
        state.budget.lost,
        state.budget.free,
        state.budget.submitted,
        state.budget.evictions,
        state.budget.fallbacks,
        state.budget.reissues,
    );

    draw(&mut subject, &final_scene)?;
    assert_upload_bounds(&subject, "after storm");
    let actual = read(&mut subject)?;
    assert_same(&actual, &expected, "storm recovery");
    Ok(())
}

fn storm_data(points: usize) -> LineData {
    let denominator = points.saturating_sub(1).max(1) as f64;
    let mut data = Vec::with_capacity(points);
    for index in 0..points {
        let t = index as f64 / denominator;
        let y = (t * 12.0 * std::f64::consts::PI).sin() * 40.0;
        data.push([t * denominator, y]);
    }
    LineData::from_points(data)
}

/// A single frame whose upload exceeds one slot must use native writes and
/// still match a control frame.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn upload_over_budget_frame_falls_back_and_matches_control()
-> Result<(), Box<dyn std::error::Error>> {
    let line = Line2D::new(
        LineId::new(21),
        storm_data(999_000),
        LineStyle {
            color: [0.1, 0.5, 0.1, 1.0],
            width_points: 3.0,
            visible: true,
        },
    )?;
    let view = LineView::from_ranges(
        [0.0, 998_999.0],
        [-100.0, 100.0],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        100.0,
    )?;
    let request = LineRenderRequest {
        line: &line,
        view,
        appearance: LineAppearance::default(),
        dash: None,
    };

    let mut control = renderer()?;
    control.draw_frame(std::slice::from_ref(&request))?;
    let expected = read(&mut control)?;

    let mut subject = renderer()?;
    subject.draw_frame(std::slice::from_ref(&request))?;
    let state = subject.line.upload_state();
    assert!(
        state.budget.fallbacks >= 1,
        "a frame above {MAX_SLOT_BYTES} bytes must fall back"
    );
    assert_upload_bounds(&subject, "over budget");
    let actual = read(&mut subject)?;
    assert_same(&actual, &expected, "over budget frame");
    Ok(())
}

/// A dropped encoder leaves staged bytes unsubmitted and the transaction open.
/// Clearing resident resources and drawing again must not leak the stale
/// transaction into the new frame.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn upload_stale_transaction_survives_clear_and_rebuild() -> Result<(), Box<dyn std::error::Error>> {
    let first = Scene::new(
        &[[16.0, 20.0], [144.0, 20.0]],
        &[6.0, 3.0],
        0.0,
        [[60.0, 10.0], [100.0, 70.0], [144.0, 70.0]],
    )?;
    let update = Scene::new(
        &[[16.0, 20.0], [96.0, 44.0]],
        &[4.0, 2.0],
        1.5,
        [[40.0, 60.0], [90.0, 10.0], [144.0, 30.0]],
    )?;

    let mut control = renderer()?;
    draw(&mut control, &first)?;
    control.clear_line_resources();
    draw(&mut control, &update)?;
    let expected = read(&mut control)?;

    let mut subject = renderer()?;
    let plan = prepare(&mut subject, &first)?;
    let mut encoder = subject
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("GX upload abandoned encoder"),
        });
    subject.line.encode_compute_tracked(&mut encoder, &plan)?;
    drop(encoder);
    assert!(subject.line.upload_state().token.is_some());

    subject.clear_line_resources();
    draw(&mut subject, &update)?;
    let actual = read(&mut subject)?;
    assert_same(&actual, &expected, "clear after abandoned encoder");
    Ok(())
}

/// A plan from another renderer must be rejected before any upload state
/// change, even when both renderers happen to use the same frame id.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn upload_foreign_plan_is_rejected_before_state_change() -> Result<(), Box<dyn std::error::Error>> {
    let scene = Scene::new(
        &[[16.0, 20.0], [144.0, 20.0]],
        &[6.0, 3.0],
        0.0,
        [[60.0, 10.0], [100.0, 70.0], [144.0, 70.0]],
    )?;
    let mut first = renderer()?;
    let mut second = renderer()?;
    let plan_first = prepare(&mut first, &scene)?;
    let plan_second = prepare(&mut second, &scene)?;
    assert_eq!(plan_first.frame_id(), plan_second.frame_id());
    let token = plan_first.frame_id();
    assert_eq!(first.line.upload_state().token, Some(token));

    assert!(matches!(
        first.line.commit_compute(&plan_second),
        Err(LineError::PlanInstanceMismatch { .. })
    ));
    assert_eq!(first.line.upload_state().token, Some(token));
    assert!(matches!(
        first.line.abort_compute(&plan_second),
        Err(LineError::PlanInstanceMismatch { .. })
    ));
    assert_eq!(first.line.upload_state().token, Some(token));

    first.line.abort_compute(&plan_first)?;
    assert_eq!(first.line.upload_state().token, None);
    Ok(())
}
