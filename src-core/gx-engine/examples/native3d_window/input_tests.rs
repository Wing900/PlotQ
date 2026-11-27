use super::*;
use matplotlib_gx_core::interaction::Phase;

#[test]
fn every_host_boundary_discards_capture_and_motion() {
    for boundary in [
        Boundary::Focus,
        Boundary::Resize,
        Boundary::Scale,
        Boundary::Occluded,
        Boundary::Close,
    ] {
        for pending in [false, true] {
            let mut demo = picking::Demo::new();
            let size = PhysicalSize::new(960, 720);
            let [x, y] = demo.first_point(picking::Demo::camera(), size).unwrap();
            demo.press(picking::Demo::camera(), size, [x, y]).unwrap();
            demo.queue_motion([x + 15., y - 10.]);
            if pending {
                demo.release();
            }
            let mut drag = true;
            let mut cursor = Some((x, y));
            cancel_capture(boundary, Some(&mut demo), &mut drag, &mut cursor);
            assert!(!drag && cursor.is_none());
            assert_eq!(
                demo.trace_view(picking::Demo::camera(), size).phase,
                Phase::Idle
            );
            assert!(!demo.flush_motion());
        }
    }
}

#[test]
fn physical_pixel_drag_scales_once_and_zero_viewport_rejects() {
    let mut displacements = Vec::new();
    for scale in [1., 1.5, 2.] {
        let mut demo = picking::Demo::new();
        let size = PhysicalSize::new((960. * scale) as u32, (720. * scale) as u32);
        let request = picking::Demo::camera();
        let [x, y] = demo.first_point(request, size).unwrap();
        let before = demo.trace_view(request, size).xyz.unwrap();
        demo.press(request, size, [x, y]).unwrap();
        demo.queue_motion([x + 12. * scale, y - 8. * scale]);
        assert!(demo.flush_motion());
        let after = demo.trace_view(request, size).xyz.unwrap();
        displacements.push(std::array::from_fn::<_, 3, _>(|i| after[i] - before[i]));
        cancel_capture(Boundary::Scale, Some(&mut demo), &mut false, &mut None);
        assert!(
            demo.press(request, PhysicalSize::new(0, 0), [x, y])
                .is_none()
        );
    }
    for d in &displacements[1..] {
        for i in 0..3 {
            assert!((d[i] - displacements[0][i]).abs() < 1e-12);
        }
    }
}

#[test]
fn focus_hover_hint_is_not_restored_across_a_viewport_change() {
    let origin = winit::dpi::PhysicalPosition::new(100, 100);
    let size = PhysicalSize::new(960, 720);
    let hint = PointerHint {
        pixel: (300., 400.),
        origin,
        size,
        scale: 1.5,
    };
    assert_eq!(hint.restore(origin, size, 1.5), Some((300., 400.)));
    assert_eq!(hint.restore(origin, size, 2.), None);
    assert_eq!(hint.restore(origin, PhysicalSize::new(0, 0), 1.5), None);
    assert_eq!(hint.restore(origin, PhysicalSize::new(961, 720), 1.5), None);
    assert_eq!(
        hint.restore(winit::dpi::PhysicalPosition::new(101, 100), size, 1.5),
        None
    );
}
