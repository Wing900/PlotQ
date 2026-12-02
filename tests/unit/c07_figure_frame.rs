//! Required hardware tests: one figure frame, ordered native strokes and text.
#![allow(clippy::expect_used, clippy::unwrap_used)]
use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::chart::figure::{FigureFrame, FigureItem, FigurePrimitive};
use matplotlib_gx_core::render::primitives::text::{TextLabelId, resident::OverlayLabel};
use matplotlib_gx_core::render::{
    Antialiasing, LineAppearance, LineRenderRequest, LineView, OffscreenRenderer, RendererConfig,
};
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};
#[cfg(feature = "experimental-depth")]
#[path = "c07_figure_alpha.rs"]
mod alpha;
#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;
#[path = "c07_figure_msaa.rs"]
mod msaa;
#[path = "c07_figure_rect.rs"]
mod rect;
#[path = "c07_figure_resize.rs"]
mod resize;

fn setup() -> (OffscreenRenderer, TextService) {
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 64,
        antialiasing: Antialiasing::None,
        background_srgb8: [255; 4],
        ..RendererConfig::default()
    })
    .expect("mandatory hardware adapter");
    eprintln!("c07-figure adapter={:?}", renderer.info());
    renderer
        .init_resident_text(8, 512, 2048, 8)
        .expect("overlay");
    let service =
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("fonts");
    (renderer, service)
}
fn label(service: &mut TextService) -> OverlayLabel {
    OverlayLabel {
        id: TextLabelId::new(0, 0),
        shaped: service
            .measure(
                "MMMM",
                TextStyle {
                    font_size_pt: 18.,
                    dpi: 100.,
                    weight: 400,
                    italic: false,
                    wrap: TextWrap::None,
                },
            )
            .expect("shape")
            .shaped,
        pen_x: 12.,
        baseline_y: 25.,
        color: [0, 0, 255, 255],
        clip: None,
        painter_rank: 0,
        rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
    }
otlib_gx_core::text::TextRotation::Quarter(0),
    }
}
fn line(id: u64) -> Line2D {
    Line2D::new(
        LineId::new(id),
        LineData::from_points(vec![[0., 32.], [128., 32.]]),
        LineStyle {
            color: [1., 0., 0., 1.],
            width_points: 30.,
            visible: true,
        },
    )
    .expect("line")
}
fn request(line: &Line2D) -> LineRenderRequest<'_> {
    LineRenderRequest {
        line,
        view: LineView::from_ranges([0., 128.], [0., 64.], [128., 64.], 100.).expect("view"),
        appearance: LineAppearance::default(),
        dash: None,
    }
}
fn item(primitive: FigurePrimitive, clip: Option<ClipRect>) -> FigureItem {
    FigureItem { primitive, clip }
}
fn pixel(bytes: &[u8], x: usize, y_from_top: usize) -> &[u8] {
    &bytes[(y_from_top * 128 + x) * 4..(y_from_top * 128 + x + 1) * 4]
}

#[test]
fn strokes_and_text_interleave_in_one_pass_without_final_overlay_override() {
    let (mut renderer, mut service) = setup();
    let labels = [label(&mut service)];
    let red = line(1);
    let strokes = [request(&red)];
    let items = [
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
        .expect("line then text");
    assert_eq!(
        (
            receipt.clear_count,
            receipt.render_passes,
            receipt.frame_submissions
        ),
        (1, 1, 1)
    );
    assert!(receipt.resident.expect("text receipt").published);
    let text_on_top = renderer.readback().expect("pixels").rgba;
    let items = [items[1], items[0]];
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("text then line");
    let stroke_on_top = renderer.readback().expect("pixels").rgba;
    assert_ne!(
        text_on_top, stroke_on_top,
        "native painter order must affect overlap"
    );
    let blue = |p: &&[u8]| u16::from(p[2]) > u16::from(p[0]) + u16::from(p[0].min(32));
    assert!(text_on_top.chunks_exact(4).filter(blue).count() > 40);
    assert_eq!(stroke_on_top.chunks_exact(4).filter(blue).count(), 0);
}

#[test]
fn per_item_clips_restore_full_target_and_empty_items_do_not_draw() {
    let (mut renderer, mut service) = setup();
    let labels = [label(&mut service)];
    let red = line(2);
    let strokes = [request(&red)];
    let left = ClipRect::from_display_pixels(0., 0., 64., 64.).expect("left");
    let empty = ClipRect::from_display_pixels(0., 0., 0., 64.).expect("empty");
    let items = [
        item(FigurePrimitive::Stroke(0), Some(left)),
        item(FigurePrimitive::Text(labels[0].id), Some(empty)),
    ];
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("clipped");
    let pixels = renderer.readback().expect("pixels").rgba;
    assert_eq!(pixel(&pixels, 100, 32), [255; 4]);
    assert_eq!(pixel(&pixels, 30, 32), [255, 0, 0, 255]);
    // Next frame removes the stroke clip and restores full-target scissor.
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
        .expect("full");
    assert_eq!(
        pixel(&renderer.readback().expect("pixels").rgba, 100, 32),
        [255, 0, 0, 255]
    );
}

#[test]
fn invalid_references_refuse_before_touching_previous_successful_pixels_and_recover() {
    let (mut renderer, mut service) = setup();
    let red = line(3);
    let strokes = [request(&red)];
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
        .expect("first");
    let previous = renderer.readback().expect("previous").rgba;
    for primitive in [
        FigurePrimitive::Stroke(1),
        FigurePrimitive::Text(TextLabelId::new(0, 1)),
    ] {
        let items = [item(primitive, None)];
        assert!(
            renderer
                .draw_figure(
                    FigureFrame {
                        strokes: &strokes,
                        labels: &[],
                        items: &items
                    },
                    &mut service
                )
                .is_err()
        );
        assert_eq!(previous, renderer.readback().expect("preserved").rgba);
    }
    let receipt = renderer
        .draw_figure(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &[],
            },
            &mut service,
        )
        .expect("empty");
    assert_eq!(
        (
            receipt.clear_count,
            receipt.render_passes,
            receipt.frame_submissions
        ),
        (1, 1, 1)
    );
    assert!(
        renderer
            .readback()
            .expect("cleared")
            .rgba
            .chunks_exact(4)
            .all(|p| p == [255; 4])
    );
}

#[test]
fn independent_stroke_transforms_and_reverse_request_order_survive_interleaving() {
    let (mut renderer, mut service) = setup();
    let a = Line2D::new(
        LineId::new(10),
        LineData::from_points(vec![[0., 16.], [128., 16.]]),
        LineStyle {
            color: [1., 0., 0., 1.],
            width_points: 4.,
            visible: true,
        },
    )
    .expect("a");
    let b = Line2D::new(
        LineId::new(11),
        LineData::from_points(vec![[0., 16.], [256., 16.]]),
        LineStyle {
            color: [0., 1., 0., 1.],
            width_points: 4.,
            visible: true,
        },
    )
    .expect("b");
    let strokes = [
        request(&a),
        LineRenderRequest {
            line: &b,
            view: LineView::from_ranges([0., 256.], [-32., 32.], [128., 64.], 100.)
                .expect("independent view"),
            appearance: LineAppearance::default(),
            dash: None,
        },
    ];
    let items = [
        item(FigurePrimitive::Stroke(1), None),
        item(FigurePrimitive::Stroke(0), None),
    ];
    let receipt = renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &[],
                items: &items,
            },
            &mut service,
        )
        .expect("two views");
    assert_eq!(receipt.strokes.encoded.slots_drawn, 2);
    let pixels = renderer.readback().expect("pixels").rgba;
    assert_eq!(pixel(&pixels, 100, 48), [255, 0, 0, 255]);
    assert_eq!(pixel(&pixels, 100, 16), [0, 255, 0, 255]);
    assert_eq!(pixel(&pixels, 100, 32), [255; 4]);
}

#[test]
fn duplicate_missing_and_invalid_native_strokes_refuse_then_text_recovers() {
    let (mut renderer, mut service) = setup();
    let labels = [label(&mut service)];
    let red = line(12);
    let strokes = [request(&red)];
    let repeated = [item(FigurePrimitive::Stroke(0), None); 2];
    assert!(
        renderer
            .draw_figure(
                FigureFrame {
                    strokes: &strokes,
                    labels: &labels,
                    items: &repeated
                },
                &mut service
            )
            .is_err()
    );
    assert!(
        renderer
            .draw_figure(
                FigureFrame {
                    strokes: &strokes,
                    labels: &labels,
                    items: &[]
                },
                &mut service
            )
            .is_err()
    );
    let mut invalid = request(&red);
    invalid.appearance.miter_limit = f32::NAN;
    let items = [
        item(FigurePrimitive::Stroke(0), None),
        item(FigurePrimitive::Text(labels[0].id), None),
    ];
    assert!(
        renderer
            .draw_figure(
                FigureFrame {
                    strokes: &[invalid],
                    labels: &labels,
                    items: &items
                },
                &mut service
            )
            .is_err()
    );
    let receipt = renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("recover aborted text preparation");
    assert!(receipt.resident.expect("text publication").published);
    assert!(
        renderer
            .readback()
            .expect("pixels")
            .rgba
            .chunks_exact(4)
            .any(|p| p[2] > 180 && p[0] < 100)
    );
}
