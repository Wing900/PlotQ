//! Required sample1/4 alpha union, order and failed-prepare recovery.
use super::*;
use matplotlib_gx_core::render::chart::figure::FigureRect;
fn alpha_line(id: u64, points: Vec<[f64; 2]>) -> Line2D {
    Line2D::new(
        LineId::new(id),
        LineData::from_points(points),
        LineStyle {
            color: [1., 0., 0., 0.5],
            width_points: 18.,
            visible: true,
        },
    )
    .expect("alpha model")
}
fn near(actual: &[u8], rgb: [u8; 3]) {
    for i in 0..3 {
        assert!(actual[i].abs_diff(rgb[i]) <= 2, "{actual:?} != {rgb:?}");
    }
    assert_eq!(actual[3], 255);
}
#[test]
fn alpha_retracing_is_one_blend_per_sample_and_artists_stack() {
    for samples in [1, 4] {
        let (mut renderer, mut service) = if samples == 1 {
            setup()
        } else {
            msaa::setup_msaa()
        };
        let a = alpha_line(810, vec![[10., 32.], [118., 32.], [10., 32.]]);
        let b = alpha_line(811, vec![[10., 32.], [118., 32.]]);
        let requests = [request(&a), request(&b)];
        let one = [item(FigurePrimitive::Stroke(0), None)];
        let first = renderer
            .draw_figure(
                FigureFrame {
                    strokes: &requests[..1],
                    labels: &[],
                    items: &one,
                },
                &mut service,
            )
            .expect("alpha figure");
        assert_eq!(first.frame_submissions, 1);
        assert_eq!(first.render_passes, 1);
        near(
            pixel(&renderer.readback().expect("pixels").rgba, 64, 32),
            [255, 188, 188],
        );
        let two = [
            item(FigurePrimitive::Stroke(0), None),
            item(FigurePrimitive::Stroke(1), None),
        ];
        let receipt = renderer
            .draw_figure(
                FigureFrame {
                    strokes: &requests,
                    labels: &[],
                    items: &two,
                },
                &mut service,
            )
            .expect("two alpha artists");
        assert_eq!(receipt.render_passes, 2);
        assert_eq!(receipt.command_buffers, 1);
        near(
            pixel(&renderer.readback().expect("pixels").rgba, 64, 32),
            [255, 137, 137],
        );
    }
}
#[test]
fn alpha_text_rect_clip_and_prepare_failure_preserve_committed_pixels() {
    for samples in [1, 4] {
        let (mut renderer, mut service) = if samples == 1 {
            setup()
        } else {
            msaa::setup_msaa()
        };
        let labels = [label(&mut service)];
        let a = alpha_line(820, vec![[0., 32.], [128., 32.]]);
        let requests = [request(&a)];
        let items = [
            item(
                FigurePrimitive::Rect(FigureRect {
                    bounds: [0., 0., 128., 64.],
                    color: [0., 1., 0., 1.],
                }),
                None,
            ),
            item(
                FigurePrimitive::Stroke(0),
                Some(ClipRect::from_display_pixels(0., 0., 64., 64.).expect("clip")),
            ),
            item(FigurePrimitive::Text(labels[0].id), None),
        ];
        let receipt = renderer
            .draw_figure(
                FigureFrame {
                    strokes: &requests,
                    labels: &labels,
                    items: &items,
                },
                &mut service,
            )
            .expect("mixed alpha");
        assert_eq!(receipt.render_passes, 3);
        let old = renderer.readback().expect("pixels").rgba;
        // Sample below the M glyph baseline, still inside the wide stroke.
        near(pixel(&old, 50, 42), [188, 188, 0]);
        near(pixel(&old, 100, 42), [0, 255, 0]);
        assert!(
            old.chunks_exact(4)
                .filter(|p| p[0] < 3 && p[1] < 3 && p[2] > 250)
                .count()
                > 5
        );
        let prefix = alpha_line(821, vec![[0., 48.], [128., 48.]]);
        let bad = alpha_line(822, vec![[1e30, 1e30], [1e30 + 1e20, 1e30 + 1e20]]);
        let invalid = [request(&prefix), request(&bad)];
        let bad_items = [
            item(FigurePrimitive::Stroke(0), None),
            item(FigurePrimitive::Stroke(1), None),
        ];
        assert!(
            renderer
                .draw_figure(
                    FigureFrame {
                        strokes: &invalid,
                        labels: &[],
                        items: &bad_items
                    },
                    &mut service
                )
                .is_err()
        );
        assert_eq!(renderer.readback().expect("old pixels").rgba, old);
        renderer
            .draw_figure(
                FigureFrame {
                    strokes: &requests,
                    labels: &labels,
                    items: &items,
                },
                &mut service,
            )
            .expect("retry");
        assert_eq!(renderer.readback().expect("retry pixels").rgba, old);
    }
}
