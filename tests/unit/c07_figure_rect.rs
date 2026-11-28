//! Rect integration cases, part of the mandatory Figure hardware target.
use super::*;
use matplotlib_gx_core::render::chart::figure::{FigureFrameReceipt, FigureRect};

fn rect(bounds: [f64; 4], color: [f32; 4], clip: Option<ClipRect>) -> FigureItem {
    item(FigurePrimitive::Rect(FigureRect { bounds, color }), clip)
}
fn render(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    items: &[FigureItem],
) -> FigureFrameReceipt {
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items,
            },
            service,
        )
        .expect("rect frame")
}
fn linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn encoded(v: f64) -> u8 {
    ((if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }) * 255.)
        .round() as u8
}
fn near(pixel: &[u8], expected: [u8; 4]) {
    for (actual, expected) in pixel.iter().zip(expected) {
        // Each blend writes a quantized sRGB8 attachment; two stages permit
        // at most two byte steps versus the unquantized analytical reference.
        assert!(
            actual.abs_diff(expected) <= 2,
            "actual={pixel:?}, expected channel={expected}"
        );
    }
}

#[test]
fn rect_stroke_text_order_shares_one_pass_and_no_user_identity() {
    let (mut renderer, mut service) = setup();
    let labels = [label(&mut service)];
    let red = line(0); // Same numeric user-id as the label slot, no rect ID needed.
    let strokes = [request(&red)];
    let green = rect([0., 0., 128., 64.], [0., 1., 0., 1.], None);
    let items = [
        green,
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
        .expect("rect line text");
    assert_eq!(
        (
            receipt.clear_count,
            receipt.render_passes,
            receipt.frame_submissions
        ),
        (1, 1, 1)
    );
    assert_eq!(receipt.rect_draws, 1);
    assert_eq!(receipt.rect_buffer_bytes, 32);
    let first = renderer.readback().expect("pixels").rgba;
    assert!(
        first
            .chunks_exact(4)
            .any(|p| p[2] > 180 && p[0] < 100 && p[1] < 100)
    );
    assert_eq!(pixel(&first, 100, 32), [255, 0, 0, 255]);
    assert_eq!(pixel(&first, 100, 0), [0, 255, 0, 255]);
    let items = [items[1], items[2], green];
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &items,
            },
            &mut service,
        )
        .expect("rect last");
    assert!(
        renderer
            .readback()
            .expect("pixels")
            .rgba
            .chunks_exact(4)
            .all(|p| p == [0, 255, 0, 255])
    );
}

#[test]
fn fractional_alpha_uses_linear_light_source_over_in_both_orders() {
    let (mut renderer, mut service) = setup();
    let red = rect([0., 0., 128., 64.], [1., 0., 0., 0.5], None);
    let blue = rect([0., 0., 128., 64.], [0., 0., 1., 0.5], None);
    for (items, expected) in [
        (
            [red, blue],
            [encoded(0.5), encoded(0.25), encoded(0.75), 255],
        ),
        (
            [blue, red],
            [encoded(0.75), encoded(0.25), encoded(0.5), 255],
        ),
    ] {
        let receipt = render(&mut renderer, &mut service, &items);
        assert_eq!(receipt.rect_draws, 2);
        let pixels = renderer.readback().expect("pixels").rgba;
        near(pixel(&pixels, 40, 30), expected);
    }
    let color = [0.2, 0.6, 0.8, 0.5];
    render(
        &mut renderer,
        &mut service,
        &[rect([0., 0., 128., 64.], color, None)],
    );
    let expected = [
        encoded(linear(f64::from(color[0])) * 0.5 + 0.5),
        encoded(linear(f64::from(color[1])) * 0.5 + 0.5),
        encoded(linear(f64::from(color[2])) * 0.5 + 0.5),
        255,
    ];
    near(
        pixel(&renderer.readback().expect("pixels").rgba, 40, 30),
        expected,
    );
}

#[test]
fn rect_clip_empty_and_offscreen_geometry_restore_scissor_without_extra_clear() {
    let (mut renderer, mut service) = setup();
    let left = ClipRect::from_display_pixels(0., 0., 64., 64.).expect("left");
    let empty = ClipRect::from_display_pixels(0., 0., 0., 64.).expect("empty");
    let items = [
        rect([0., 0., 128., 64.], [1., 0., 0., 1.], Some(left)),
        rect([64., 0., 128., 64.], [0., 1., 0., 1.], None),
        rect([0., 0., 128., 64.], [0., 0., 1., 1.], Some(empty)),
        rect([0., 0., 0., 64.], [0., 0., 1., 1.], None),
        rect([200., 0., 250., 64.], [0., 0., 1., 1.], None),
    ];
    let receipt = render(&mut renderer, &mut service, &items);
    assert_eq!(receipt.rect_draws, 2);
    let pixels = renderer.readback().expect("pixels").rgba;
    assert_eq!(pixel(&pixels, 30, 32), [255, 0, 0, 255]);
    assert_eq!(pixel(&pixels, 100, 32), [0, 255, 0, 255]);
    // Huge finite coordinates clip before conversion to the GPU's f32 range.
    render(
        &mut renderer,
        &mut service,
        &[rect(
            [-f64::MAX, -f64::MAX, f64::MAX, f64::MAX],
            [0., 0., 1., 1.],
            None,
        )],
    );
    assert!(
        renderer
            .readback()
            .expect("huge coverage")
            .rgba
            .chunks_exact(4)
            .all(|p| p == [0, 0, 255, 255])
    );
}

#[test]
fn invalid_rect_inputs_preserve_last_frame_and_identical_payload_reuses_buffer() {
    let (mut renderer, mut service) = setup();
    let good = rect([0., 0., 128., 64.], [1., 0., 0., 1.], None);
    let first = render(&mut renderer, &mut service, &[good]);
    assert_eq!(first.rect_buffer_bytes, 32);
    let previous = renderer.readback().expect("initial").rgba;
    let stable = render(&mut renderer, &mut service, &[good]);
    assert_eq!(stable.rect_buffer_bytes, 0);
    for bad in [
        rect([f64::NAN, 0., 128., 64.], [1.; 4], None),
        rect([0., 0., f64::INFINITY, 64.], [1.; 4], None),
        rect([128., 0., 0., 64.], [1.; 4], None),
        rect([0., 0., 128., 64.], [f32::NAN, 0., 0., 1.], None),
        rect([0., 0., 128., 64.], [1.1, 0., 0., 1.], None),
        rect([0., 0., 128., 64.], [0., 0., 0., -0.1], None),
    ] {
        assert!(
            renderer
                .draw_figure(
                    FigureFrame {
                        strokes: &[],
                        labels: &[],
                        items: &[bad]
                    },
                    &mut service
                )
                .is_err()
        );
        assert_eq!(
            previous,
            renderer.readback().expect("old pixels intact").rgba
        );
    }
    let changed = render(
        &mut renderer,
        &mut service,
        &[rect([0., 0., 128., 64.], [0., 1., 0., 1.], None)],
    );
    assert_eq!(changed.rect_buffer_bytes, 32);
    assert!(
        renderer
            .readback()
            .expect("updated")
            .rgba
            .chunks_exact(4)
            .all(|p| p == [0, 255, 0, 255])
    );
}
