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
            scene: &mut self.scene,
        }
    }
    fn frame(&mut self) -> FrameCtx<'_> {
        FrameCtx {
            scene: &mut self.scene,
            input: &self.input,
            view: &mut self.view,
            logical: [128.; 2],
            delta: 0.,
            pan_applied: false,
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
        h.frame()
            .set_mesh3d_style(mesh, FillStyle::new().color(Color::BLUE))
            .unwrap();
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
    let mut ctx = InitCtx { scene: &mut a };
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
        InitCtx { scene: &mut a }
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
        .set_rect_style(rect, FillStyle::new().color(Color::rgba(0, 255, 0, 255)))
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
