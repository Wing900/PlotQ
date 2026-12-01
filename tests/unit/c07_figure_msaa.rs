//! Required hardware gate for ordered multisampled Figure composition.
use super::*;
use matplotlib_gx_core::render::chart::figure::FigureRect;

pub(super) fn setup_msaa() -> (OffscreenRenderer, TextService) {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 64,
        antialiasing: Antialiasing::Msaa4,
        background_srgb8: [255; 4],
        ..RendererConfig::default()
    })
    .expect("mandatory MSAA hardware");
    assert_eq!(renderer.info().sample_count, 4);
    renderer.init_resident_text(8, 512, 2048, 8).expect("text");
    let service =
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("fonts");
    (renderer, service)
}

#[test]
fn msaa_rect_stroke_text_order_resize_and_refusal() {
    let (mut renderer, mut service) = setup_msaa();
    let labels = [label(&mut service)];
    let red = line(501);
    let strokes = [request(&red)];
    let background = item(
        FigurePrimitive::Rect(FigureRect {
            bounds: [0., 0., 128., 64.],
            color: [1.; 4],
        }),
        None,
    );
    let items = [
        background,
        item(FigurePrimitive::Stroke(0), None),
        item(FigurePrimitive::Text(labels[0].id), None),
    ];
    let receipt = renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("MSAA Figure");
    assert_eq!(
        (
            receipt.clear_count,
            receipt.render_passes,
            receipt.frame_submissions,
            receipt.command_buffers
        ),
        (1, 1, 1, 1)
    );
    assert!(receipt.resident.expect("resident").published);
    let above = renderer.readback().expect("resolved image").rgba;
    let items = [items[0], items[2], items[1]];
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("reverse text order");
    let below = renderer.readback().expect("resolved reverse").rgba;
    assert_ne!(above, below);
    let blue = |p: &&[u8]| u16::from(p[2]) > u16::from(p[0]) + 32;
    assert!(above.chunks_exact(4).filter(blue).count() > 40);
    assert_eq!(below.chunks_exact(4).filter(blue).count(), 0);
    let invalid = [background, item(FigurePrimitive::Stroke(7), None)];
    assert!(
        renderer
            .draw_figure(
                FigureFrame {
                    strokes: &strokes,
                    labels: &[],
                    items: &invalid
                },
                &mut service
            )
            .is_err()
    );
    assert_eq!(renderer.readback().expect("preserved pixels").rgba, below);
    renderer.resize_target(160, 80).expect("resize MSAA");
    assert!(renderer.readback().is_err());
    renderer
        .init_resident_text(8, 512, 2048, 8)
        .expect("new overlay");
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("draw resized MSAA");
    let image = renderer.readback().expect("resized image");
    assert_eq!((image.width, image.height), (160, 80));
}

#[test]
fn msaa_diagonal_contains_partial_coverage_and_empty_frame_resolves() {
    let (mut renderer, mut service) = setup_msaa();
    let diagonal = Line2D::new(
        LineId::new(502),
        LineData::from_points(vec![[8.1, 8.2], [118.4, 52.7]]),
        LineStyle {
            color: [0., 0., 0., 1.],
            width_points: 1.2,
            visible: true,
        },
    )
    .expect("diagonal");
    let strokes = [request(&diagonal)];
    let items = [item(FigurePrimitive::Stroke(0), None)];
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &[],
                items: &items,
            },
            &mut service,
        )
        .expect("stroke-only MSAA");
    let image = renderer.readback().expect("pixels");
    let partial = image
        .rgba
        .chunks_exact(4)
        .filter(|p| p[0] > 0 && p[0] < 255 && p[0] == p[1] && p[1] == p[2])
        .count();
    assert!(
        partial > 80,
        "must resolve partially covered edge samples: {partial}"
    );
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &[],
            },
            &mut service,
        )
        .expect("empty MSAA");
    assert!(
        renderer
            .readback()
            .expect("clear")
            .rgba
            .iter()
            .all(|&b| b == 255)
    );
}
