//! Explicit DX12 tests for Figure's single-submit recovery boundary.
#![allow(clippy::expect_used)]
use super::OffscreenRenderer;
use crate::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use crate::render::chart::figure::{FigureFrame, FigureItem, FigurePrimitive};
use crate::render::{
    Antialiasing, LineAppearance, LineRenderRequest, LineTargetInfo, LineView, RendererConfig,
    StorageStrategy,
};
use crate::text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService};

fn service() -> TextService {
    let manifest = FontManifest::new()
        .with_face(FontFaceRecord {
            role: FontRole::Primary,
            family: "DejaVu Sans".into(),
            path: std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
            sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
            face_index: 0,
            weight: 400,
            license: "test fixture DejaVu".into(),
            covers_han: false,
        })
        .expect("font manifest");
    TextService::new(&manifest, TextLimits::default()).expect("fixed font")
}
fn renderer(arena: bool, antialiasing: Antialiasing) -> OffscreenRenderer {
    OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 64,
        antialiasing,
        storage: if arena {
            StorageStrategy::SharedArena
        } else {
            StorageStrategy::PerLine
        },
        ..RendererConfig::default()
    })
    .expect("mandatory DX12 hardware")
}
fn request(line: &Line2D) -> LineRenderRequest<'_> {
    LineRenderRequest {
        line,
        view: LineView::from_ranges([0., 128.], [0., 64.], [128., 64.], 100.).expect("view"),
        appearance: LineAppearance::default(),
        dash: None,
    }
}
fn run(arena: bool, antialiasing: Antialiasing) {
    let mut subject = renderer(arena, antialiasing);
    let mut cold = renderer(arena, antialiasing);
    let mut service = service();
    let mut line = Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![[0., 8.], [128., 8.]]),
        LineStyle {
            color: [1., 0., 0., 1.],
            width_points: 6.,
            visible: true,
        },
    )
    .expect("line");
    for turn in 0..3 {
        // Make A dirty even after B was cached in the previous iteration.
        line.commit(
            LineUpdate::new(line.revisions().commit).with_data(LineData::from_points(vec![
                [0., 8. + f64::from(turn)],
                [128., 8.],
            ])),
        )
        .expect("dirty abandoned A");
        // Encode A, drop it, and park its staged writes without a submission.
        let plan = subject
            .line
            .prepare_frame(
                &subject.device,
                &subject.queue,
                LineTargetInfo {
                    width: 128,
                    height: 64,
                    sample_count: subject.info.sample_count,
                },
                &[request(&line)],
            )
            .expect("abandoned prepare");
        let mut encoder = subject
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        subject
            .line
            .encode_compute_tracked(&mut encoder, &plan)
            .expect("abandoned encode");
        drop(encoder);
        subject.line.abort_compute(&plan).expect("abort");
        line.commit(
            LineUpdate::new(line.revisions().commit).with_data(LineData::from_points(vec![
                [0., 24. + f64::from(turn) * 8.],
                [64., 48.],
                [128., 24.],
            ])),
        )
        .expect("update");
        let requests = [request(&line)];
        let items = [FigureItem {
            primitive: FigurePrimitive::Stroke(0),
            clip: None,
        }];
        let frame = || FigureFrame {
            strokes: &requests,
            labels: &[],
            items: &items,
        };
        cold.draw_figure(frame(), &mut service).expect("cold frame");
        let expected = cold.readback().expect("cold pixels").rgba;
        let receipt = subject
            .draw_figure(frame(), &mut service)
            .expect("recovered Figure");
        assert_eq!(receipt.frame_submissions, 1);
        assert_eq!(
            receipt.command_buffers, 2,
            "recovery prefix and frame share one submit"
        );
        assert_eq!(subject.readback().expect("recovered pixels").rgba, expected);
        let stable = subject
            .draw_figure(frame(), &mut service)
            .expect("cached frame");
        assert_eq!((stable.frame_submissions, stable.command_buffers), (1, 1));
        assert_eq!(subject.readback().expect("stable pixels").rgba, expected);
    }
}
#[test]
#[ignore = "requires explicitly authorized DX12 hardware"]
fn figure_single_submit_recovers_independent_uploads() {
    run(false, Antialiasing::None);
}
#[test]
#[ignore = "requires explicitly authorized DX12 hardware"]
fn figure_single_submit_recovers_arena_uploads() {
    run(true, Antialiasing::None);
}
#[test]
#[ignore = "requires explicitly authorized DX12 hardware"]
fn figure_single_submit_recovers_msaa_independent_uploads() {
    run(false, Antialiasing::Msaa4);
}
#[test]
#[ignore = "requires explicitly authorized DX12 hardware"]
fn figure_single_submit_recovers_msaa_arena_uploads() {
    run(true, Antialiasing::Msaa4);
}
