//! Hardware acceptance through the same Scene/frame coordinator as the window.
#![allow(clippy::unwrap_used)]
use crate::{context::Input, scene::Scene, *};
use plotq_core::{
    render::{
        Antialiasing, OffscreenRenderer, RendererConfig, backends::composition::CompositionFailure,
        chart::figure::FigureFrameReceipt,
    },
    text::TextService,
};

struct Harness {
    scene: Scene,
    gpu: OffscreenRenderer,
    fonts: TextService,
    input: Input,
    view: View,
}
impl Harness {
    fn new(aa: Antialiasing) -> Self {
        let gpu = OffscreenRenderer::new(RendererConfig {
            antialiasing: aa,
            ..RendererConfig::new(128, 128, [255; 4])
        })
        .unwrap();
        eprintln!("plotq acceptance adapter={:?}", gpu.info());
        Self {
            scene: Scene::new().unwrap(),
            gpu,
            fonts: crate::fonts::service(&crate::fonts::FontSource::Default).unwrap(),
            input: Input::default(),
            view: View {
                center: [0., 0.],
                height: 10.,
            },
        }
    }
    fn init(&mut self) -> InitCtx<'_> {
        InitCtx {
            phase: (),
            scene: &mut self.scene,
        }
    }
    fn frame(&mut self) -> FrameCtx<'_> {
        FrameCtx {
            scene: &mut self.scene,
            phase: crate::context::FrameState {
                input: &self.input,
                view: &mut self.view,
                logical: [128.; 2],
                delta: 0.,
                pan_applied: false,
            },
        }
    }
    fn draw(&mut self) -> FigureFrameReceipt {
        self.draw_at([128; 2], 1.)
    }
    fn draw_at(&mut self, size: [u32; 2], scale: f64) -> FigureFrameReceipt {
        self.scene
            .draw(&mut self.gpu, None, &mut self.fonts, self.view, size, scale)
            .unwrap()
            .unwrap()
    }
    fn pixel(&mut self, x: usize, y: usize) -> [u8; 4] {
        let image = self.gpu.readback().unwrap();
        let offset = (y * image.width as usize + x) * 4;
        image.rgba[offset..offset + 4].try_into().unwrap()
    }
}
fn camera() -> Camera3dRequest {
    Camera3dRequest {
        limits: [[-2., 2.]; 3],
        box_aspect: [1.; 3],
        zoom: 1.,
        elev_deg: 90.,
        azim_deg: -90.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    }
}
#[cfg(feature = "bundled-font")]
#[test]
fn shared_runtime_keeps_targets_and_scene_handles_independent() {
    let gpu = GpuRuntime::new().unwrap();
    let setup = |ctx: &mut InitCtx<'_>| {
        ctx.add_line([[-2., 0.], [2., 0.]], LineStyle::new().color(Color::RED))
    };
    let (mut a, line) = App::new("a", 128, 128).offscreen_with(&gpu, setup).unwrap();
    let (mut b, _) = App::new("b", 64, 64)
        .background(Color::BLACK)
        .offscreen_with(&gpu, setup)
        .unwrap();
    drop(gpu);
    assert!(b.update(0., |ctx| ctx.set_line(line, &[])).is_err());
    a.render().unwrap();
    b.render().unwrap();
    let first = a.renderer.readback().unwrap().rgba;
    let second = b.renderer.readback().unwrap().rgba;
    assert_eq!(first.len(), 128 * 128 * 4);
    assert_eq!(second.len(), 64 * 64 * 4);
    assert_eq!(&first[..4], &[255; 4]);
    assert_eq!(&second[..4], &[0, 0, 0, 255]);
    drop(b);
    a.render().unwrap();
    assert_eq!(a.renderer.readback().unwrap().rgba, first);
}

#[test]
fn retained_line_edits_preserve_geometry_and_fall_back_when_needed() {
    let mut h = Harness::new(Antialiasing::Msaa4);
    let mut points: Vec<_> = (0..128).map(|i| [i as f64 / 16. - 4., 0.]).collect();
    let id = h.init().add_line(&points, LineStyle::new()).unwrap();
    h.draw();
    h.frame()
        .set_line_transform(id, [-1., 2.], [0., 1.])
        .unwrap();
    let moved = h.draw().strokes.prepared;
    assert_eq!(moved.data_point_scans, 0);
    assert_eq!(moved.point_upload_bytes, 0);
    assert!(h.frame().set_line_transform(id, [0., 1.], [0.; 2]).is_err());
    assert!(
        h.frame()
            .set_line_range(id, usize::MAX, &[[0., 0.]])
            .is_err()
    );
    assert!(h.frame().append_line(id, &[[0., f64::NAN]]).is_err());
    points[32][1] = 1.;
    h.frame().set_line_range(id, 32, &points[32..33]).unwrap();
    assert_eq!(h.draw().strokes.prepared.point_upload_bytes, 8);
    let partial = h.gpu.readback().unwrap().rgba;
    h.frame().set_line_owned(id, points).unwrap();
    h.draw();
    assert_eq!(h.gpu.readback().unwrap().rgba, partial);
    h.frame().set_line_range(id, 0, &[[-4., 1.]]).unwrap();
    assert_eq!(h.draw().strokes.prepared.point_upload_bytes, 128 * 8);
    h.frame().set_line_range(id, 2, &[[-3.9, 1.]]).unwrap();
    h.frame().set_line_range(id, 4, &[[-3.7, 1.]]).unwrap();
    assert_eq!(h.draw().strokes.prepared.point_upload_bytes, 128 * 8);
    h.frame().append_line(id, &[[4., 1.]]).unwrap();
    assert_eq!(h.draw().strokes.prepared.point_upload_bytes, 129 * 8);
}

#[test]
fn paths_rectangles_order_clip_updates_and_release() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut h = Harness::new(aa);
        let mut ctx = h.init();
        let rect = ctx
            .add_rect(
                [[112., 112.], [16., 16.]],
                FillStyle {
                    color: Color::rgba(0, 255, 0, 255),
                },
            )
            .unwrap();
        let path = ctx
            .add_path(
                [
                    PathCommand::MoveTo([24., 64.]),
                    PathCommand::CubicTo {
                        control1: [44., 64.],
                        control2: [84., 64.],
                        to: [104., 64.],
                    },
                ],
                LineStyle::new().width(20.).color(Color::RED),
            )
            .unwrap();
        let line = ctx
            .add_line(
                [[64., 24.], [64., 104.]],
                LineStyle::new().width(20.).color(Color::BLUE),
            )
            .unwrap();
        for id in [ObjectId::from(rect), path.into(), line.into()] {
            ctx.set_space(id, Space::Screen).unwrap();
        }
        let first = h.draw();
        assert_eq!(first.frame_submissions, 1);
        assert_eq!(h.pixel(64, 64), Color::BLUE.0);
        assert_eq!(h.pixel(40, 64), Color::RED.0);
        let stable = h.draw();
        assert_eq!(stable.strokes.prepared.curve_command_upload_bytes, 0);
        assert_eq!(stable.strokes.prepared.curve_expansions, 0);
        assert_eq!(stable.rect_buffer_bytes, 0);
        h.frame().set_z_index(path, 1).unwrap();
        assert_eq!(h.draw().strokes.prepared.curve_command_upload_bytes, 0);
        assert_eq!(h.pixel(64, 64), Color::RED.0);
        h.frame().set_color(path, Color::BLACK).unwrap();
        assert_eq!(h.draw().strokes.prepared.curve_command_upload_bytes, 0);
        assert_eq!(h.pixel(64, 64), Color::BLACK.0);
        h.frame()
            .set_path_style(path, LineStyle::new().width(10.).color(Color::BLACK))
            .unwrap();
        assert_eq!(h.draw().strokes.prepared.curve_command_upload_bytes, 0);
        assert_eq!(h.pixel(40, 70), [0, 255, 0, 255]);
        h.frame()
            .set_clip(path, Some(ClipRect::new(0., 0., 50., 128.).unwrap()))
            .unwrap();
        h.draw();
        assert_eq!(h.pixel(64, 64), Color::BLUE.0);
        assert_eq!(h.pixel(40, 64), Color::BLACK.0);
        h.frame()
            .set_path(
                path,
                &[
                    PathCommand::MoveTo([24., 40.]),
                    PathCommand::LineTo([104., 40.]),
                ],
            )
            .unwrap();
        assert!(h.draw().strokes.prepared.curve_command_upload_bytes > 0);
        assert_eq!(h.pixel(40, 40), Color::BLACK.0);
        h.frame().remove(path).unwrap();
        h.draw();
        assert_eq!(h.gpu.resident_path_count(), 0);
        assert!(h.frame().set_color(path, Color::RED).is_err());
        h.frame().set_rect(rect, [[0., 0.], [32., 32.]]).unwrap();
        h.draw();
        assert_eq!(h.pixel(40, 40), Color::WHITE.0);
        h.frame().clear().unwrap();
        h.draw();
        assert_eq!(h.gpu.resident_line_count(), 0);
        assert!(
            h.gpu
                .readback()
                .unwrap()
                .rgba
                .chunks_exact(4)
                .all(|p| p == [255; 4])
        );
    }
}
#[test]
fn mesh_opacity_depth_order_and_resize() {
    fn close(actual: [u8; 4], expected: [u8; 4]) {
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(&a, b)| a.abs_diff(b) <= 2),
            "{actual:?} vs {expected:?}"
        );
    }
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut h = Harness::new(aa);
        let mut ctx = h.init();
        ctx.set_camera3d(camera()).unwrap();
        let mut plane = |z, color| {
            ctx.add_mesh3d(
                [[-1., -1., z], [1., -1., z], [1., 1., z], [-1., 1., z]],
                &[0, 1, 2, 0, 2, 3],
                FillStyle::new().color(color),
            )
            .unwrap()
        };
        let red = Color::rgba(255, 0, 0, 128);
        let blue = Color::rgba(0, 0, 255, 128);
        let front = plane(1., red);
        let back = plane(-1., blue);
        h.draw();
        close(h.pixel(64, 64), [159, 63, 159, 255]);
        h.frame().set_z_index(front, 1).unwrap();
        h.draw();
        close(h.pixel(64, 64), [159, 63, 159, 255]);
        h.frame().set_color(front, Color::BLACK).unwrap();
        h.draw();
        close(h.pixel(64, 64), Color::BLACK.0);
        h.frame().set_color(front, Color::rgba(0, 0, 0, 0)).unwrap();
        h.draw();
        close(h.pixel(64, 64), [127, 127, 255, 255]);
        h.frame().set_color(front, red).unwrap();
        h.frame().set_color(back, Color::BLACK).unwrap();
        h.draw_at([160, 160], 1.);
        close(h.pixel(80, 80), [128, 0, 0, 255]);
        let stable = h.draw_at([160, 160], 1.);
        assert_eq!(stable.scenes3d[0].geometry_upload_bytes, 0);
        close(h.pixel(80, 80), [128, 0, 0, 255]);
    }
}

#[test]
fn native3d_residency_camera_rollback_and_lifecycle() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut h = Harness::new(aa);
        let mut ctx = h.init();
        ctx.set_camera3d(camera()).unwrap();
        let mesh = ctx
            .add_mesh3d(
                [[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]],
                &[0, 1, 2, 0, 2, 3],
                FillStyle {
                    color: Color::rgba(0, 255, 0, 255),
                },
            )
            .unwrap();
        let line = ctx
            .add_line3d(
                [[-1., 0.5, 1.], [1., 0.5, 1.]],
                LineStyle::new().width(4.).color(Color::BLUE),
            )
            .unwrap();
        let scatter = ctx
            .add_scatter3d(
                [[0., 0., 1.]],
                ScatterStyle::new().size(16.).color(Color::RED),
            )
            .unwrap();
        let first = h.draw();
        assert_eq!(first.scenes3d[0].object_count, 3);
        assert_eq!(h.pixel(64, 64), Color::RED.0);
        let stable = h.draw();
        assert_eq!(stable.scenes3d[0].geometry_upload_bytes, 0);
        assert_eq!(stable.scenes3d[0].camera_upload_bytes, 0);
        h.frame()
            .set_line3d(line, &[[-0.5, 0.5, 1.], [0.5, 0.5, 1.]])
            .unwrap();
        assert!(h.draw().scenes3d[0].geometry_upload_bytes > 0);
        h.frame().set_scatter3d(scatter, &[[1.5, 0., 1.]]).unwrap();
        assert!(h.draw().scenes3d[0].geometry_upload_bytes > 0);
        assert_eq!(h.pixel(64, 64), [0, 255, 0, 255]);
        h.frame().set_scatter3d(scatter, &[[0., 0., 1.]]).unwrap();
        h.draw();
        let triangle = [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]];
        h.frame().set_mesh3d(mesh, &triangle, &[0, 1, 2]).unwrap();
        assert!(h.draw().scenes3d[0].geometry_upload_bytes > 0);
        assert_eq!(
            h.frame()
                .set_mesh3d(mesh, &triangle, &[0, 1, 99])
                .unwrap_err()
                .kind(),
            AppErrorKind::InvalidInput
        );
        h.frame()
            .set_line3d_style(line, LineStyle::new().width(6.).color(Color::BLACK))
            .unwrap();
        assert_eq!(h.draw().scenes3d[0].geometry_upload_bytes, 0);
        let mut rotated = camera();
        rotated.azim_deg += 15.;
        h.frame().set_camera3d(rotated).unwrap();
        let moved = h.draw();
        assert_eq!(moved.scenes3d[0].geometry_upload_bytes, 0);
        assert!(moved.scenes3d[0].camera_upload_bytes > 0);
        h.frame().set_visible(scatter, false).unwrap();
        h.draw();
        assert_eq!(h.pixel(64, 64), [0, 255, 0, 255]);
        h.frame().set_color(mesh, Color::BLUE).unwrap();
        h.gpu
            .refuse_next_composition_for_probe(CompositionFailure::AfterView(0));
        assert!(
            h.scene
                .draw(&mut h.gpu, None, &mut h.fonts, h.view, [128; 2], 1.)
                .is_err()
        );
        assert_eq!(h.pixel(64, 64), [0, 255, 0, 255]);
        assert!(h.draw().scenes3d[0].geometry_upload_bytes > 0);
        assert_eq!(h.pixel(64, 64), Color::BLUE.0);
        h.frame().set_visible(scatter, true).unwrap();
        h.draw();
        assert_eq!(h.pixel(64, 64), Color::RED.0);
        h.frame().remove(mesh).unwrap();
        h.frame().remove(scatter).unwrap();
        assert_eq!(h.draw().scenes3d[0].object_count, 1);
        h.frame().clear().unwrap();
        assert!(h.draw().scenes3d.is_empty());
        assert!(
            h.gpu
                .readback()
                .unwrap()
                .rgba
                .chunks_exact(4)
                .all(|p| p == [255; 4])
        );
    }
}
#[test]
fn cpu_validation_handles_and_atomic_rejection() {
    let mut a = Scene::new().unwrap();
    let mut b = Scene::new().unwrap();
    let mut ctx = InitCtx {
        phase: (),
        scene: &mut a,
    };
    assert!(
        ctx.add_path([PathCommand::LineTo([0., 0.])], LineStyle::new())
            .is_err()
    );
    assert!(
        ctx.add_mesh3d([[0.; 3]], &[1, 0, 0], FillStyle::default())
            .is_err()
    );
    assert!(
        ctx.add_scatter3d([[f64::NAN; 3]], ScatterStyle::new())
            .is_err()
    );
    assert!(
        ctx.add_line3d([[0.; 3]], LineStyle::new().width(-1.))
            .is_err()
    );
    let path = ctx.add_path([], LineStyle::new()).unwrap();
    let line = ctx.add_line3d([], LineStyle::new()).unwrap();
    assert_eq!(
        ctx.set_space(line, Space::Screen).unwrap_err().kind(),
        AppErrorKind::Unsupported
    );
    assert_eq!(
        b.node_mut(path.0).err().unwrap().kind(),
        AppErrorKind::InvalidHandle
    );
    a.remove(path.0).unwrap();
    assert_eq!(
        a.node_mut(path.0).err().unwrap().kind(),
        AppErrorKind::InvalidHandle
    );
    assert_eq!(
        InitCtx {
            phase: (),
            scene: &mut a
        }
        .add_rect([[f64::NAN; 2]; 2], FillStyle::new())
        .unwrap_err()
        .kind(),
        AppErrorKind::InvalidInput
    );
    assert_eq!(
        AppError::new("application").kind(),
        AppErrorKind::Application
    );
}

#[test]
fn mixed_epochs_clip_styles_resize_and_dpi() {
    let mut h = Harness::new(Antialiasing::Msaa4);
    let mut ctx = h.init();
    ctx.set_camera3d(camera()).unwrap();
    ctx.add_mesh3d(
        [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]],
        &[0, 1, 2],
        FillStyle::new().color(Color::BLACK),
    )
    .unwrap();
    let rect = ctx
        .add_rect(
            [[40., 40.], [88., 88.]],
            FillStyle::new().color(Color::BLUE),
        )
        .unwrap();
    ctx.set_space(rect, Space::Screen).unwrap();
    let point = ctx
        .add_scatter3d([[0.; 3]], ScatterStyle::new().size(16.).color(Color::RED))
        .unwrap();
    assert_eq!(h.draw().scenes3d.len(), 2);
    assert_eq!(h.pixel(64, 64), Color::RED.0);
    h.frame().set_z_index(point, -1).unwrap();
    assert_eq!(h.draw().scenes3d.len(), 1);
    assert_eq!(h.pixel(64, 64), Color::BLUE.0);
    h.frame()
        .set_color(rect, Color::rgba(0, 255, 0, 255))
        .unwrap();
    h.draw();
    assert_eq!(h.pixel(64, 64), [0, 255, 0, 255]);
    h.frame().set_rect(rect, [[0.; 2]; 2]).unwrap();
    h.frame()
        .set_clip(point, Some(ClipRect::new(0., 0., 32., 128.).unwrap()))
        .unwrap();
    h.draw();
    assert_eq!(h.pixel(64, 64), Color::BLACK.0);
    h.frame().set_clip(point, None).unwrap();
    h.frame()
        .set_scatter3d_style(point, ScatterStyle::new().size(20.).color(Color::RED))
        .unwrap();
    h.gpu.resize_target(256, 256).unwrap();
    assert!(h.draw_at([256; 2], 2.).scenes3d[0].geometry_upload_bytes > 0);
    assert_eq!(h.pixel(128, 128), Color::RED.0);
    assert_eq!(h.pixel(146, 128), Color::RED.0);
    let stable = h.draw_at([256; 2], 2.);
    assert_eq!(stable.scenes3d[0].geometry_upload_bytes, 0);
    assert_eq!(stable.scenes3d[0].camera_upload_bytes, 0);
}

#[test]
fn sampled_line_matches_xy_across_layout_changes() {
    for (x0, step) in [(-4., 1. / 4096.), (4., -0.0002)] {
        let mut h = Harness::new(Antialiasing::Msaa4);
        let n = 32769;
        let xy = |values: &[f64]| {
            values
                .iter()
                .enumerate()
                .map(|(i, y)| [x0 + i as f64 * step, *y])
                .collect::<Vec<_>>()
        };
        let initial = vec![0.; n];
        let mut y = (0..n)
            .map(|i| (i as f64 * 0.0007).sin())
            .collect::<Vec<_>>();
        let mut ordinary = xy(&y);
        // Allocate a different line before the sampled one to exercise nonzero bases.
        h.init()
            .add_line([[-2., 3.], [2., 3.]], LineStyle::new())
            .unwrap();
        let id = h
            .init()
            .add_sampled_line(x0, step, initial.clone(), LineStyle::new())
            .unwrap();
        h.draw();
        let mut bad = vec![1.; n - 1];
        assert!(h.frame().swap_line_y(id, &mut bad).is_err());
        assert_eq!(bad.len(), n - 1);
        assert_eq!(h.draw().strokes.prepared.point_upload_bytes, 0);
        h.frame().swap_line_y(id, &mut y).unwrap();
        assert_eq!(y, initial);
        assert_eq!(h.draw().strokes.prepared.point_upload_bytes, n as u64 * 4);
        let sampled = h.gpu.readback().unwrap().rgba;
        for merge in [true, false] {
            h.gpu.set_merge_points(merge);
            h.draw();
            assert_eq!(h.gpu.readback().unwrap().rgba, sampled);
        }
        h.frame().set_line(id, &ordinary).unwrap();
        h.draw();
        assert_eq!(h.gpu.readback().unwrap().rgba, sampled);
        assert!(h.frame().swap_line_y(id, &mut y).is_err());
        ordinary[7][1] += 1.;
        h.frame().swap_line(id, &mut ordinary).unwrap();
        assert_eq!(ordinary[7][1], (7f64 * 0.0007).sin());
        h.draw();
    }
}

#[cfg(feature = "experimental-join-filter")]
#[test]
fn line_join_filter_matches_full_clip_and_resets_between_frames() {
    let mut h = Harness::new(Antialiasing::Msaa4);
    let expected = u32::from(h.gpu.info().adapter == "Apple M3" && h.gpu.info().backend == "Metal");
    let n = 262_145;
    let id = h
        .init()
        .add_sampled_line(-4., 8. / (n - 1) as f64, vec![0.; n], LineStyle::new())
        .unwrap();
    let full = ClipRect::new(0., 0., 128., 128.).unwrap();
    // Alternate smooth, locally retraced and flat inputs on the same line.
    for (width, frequency, retrace) in [
        (1.5, 0.001, false),
        (1.5, 0.001, true),
        (3., 0.015, false),
        (3., 0.001, true),
        (0.75, 0., false),
        (2., 0.0001, false),
    ] {
        let mut values = (0..n)
            .map(|i| {
                let offset = if retrace { 0.07 * (i % 3) as f64 } else { 0. };
                3. * (frequency * i as f64).sin() + offset
            })
            .collect();
        h.frame().swap_line_y(id, &mut values).unwrap();
        h.frame()
            .set_line_style(id, LineStyle::new().width(width))
            .unwrap();
        h.frame().set_clip(id, None).unwrap();
        let stats = h.draw().strokes;
        assert_eq!(stats.compute.join_filter_calls, expected);
        if expected == 0 {
            assert_eq!(stats.encoded.indirect_draws, 0);
        } else {
            assert!(matches!(stats.encoded.indirect_draws, 2 | 4));
        }
        let filtered = h.gpu.readback().unwrap().rgba;
        // A full clip keeps the viewport unchanged and forces direct joins.
        h.frame().set_clip(id, Some(full)).unwrap();
        assert_eq!(h.draw().strokes.compute.join_filter_calls, 0);
        assert!(h.gpu.readback().unwrap().rgba == filtered, "width {width}");
    }
    h.frame().set_clip(id, None).unwrap();
    h.frame()
        .set_line_style(id, LineStyle::new().color(Color::rgba(0, 0, 0, 128)))
        .unwrap();
    assert_eq!(h.draw().strokes.compute.join_filter_calls, 0);
}
