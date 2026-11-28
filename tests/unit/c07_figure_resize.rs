use super::*;
#[test]
fn resize_rejects_bad_sizes_preserves_pixels_then_invalidates_until_draw() {
    let (mut renderer, mut service) = setup();
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &[],
            },
            &mut service,
        )
        .expect("first");
    let old = renderer.readback().expect("old").rgba;
    assert!(renderer.resize_target(0, 64).is_err());
    assert!(renderer.resize_target(u32::MAX, 64).is_err());
    assert_eq!(old, renderer.readback().expect("preserved").rgba);
    renderer.resize_target(96, 80).expect("resize");
    assert!(renderer.readback().is_err());
    renderer
        .draw_figure(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &[],
            },
            &mut service,
        )
        .expect("new frame");
    let image = renderer.readback().expect("new pixels");
    assert_eq!(
        (image.width, image.height, image.rgba.len()),
        (96, 80, 96 * 80 * 4)
    );
}
