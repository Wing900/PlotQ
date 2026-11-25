use super::*;
fn start(d: &mut Demo, pixel_delta: Pixel) -> Pixel {
    let request = Demo::camera();
    let size = PhysicalSize::new(960, 720);
    let camera = solve_camera3d(request).unwrap();
    let [x, y, _] = Demo::project(&camera, size, d.owner[0].xyz).unwrap();
    d.press(request, size, [x, y]).unwrap();
    d.motion([x + pixel_delta[0], y + pixel_delta[1]]);
    [x, y]
}
#[test]
fn release_consumes_latest_motion_before_proposal() {
    let mut d = Demo::new();
    let [x, y] = start(&mut d, [0., 0.]);
    let owner = d.owner.clone();
    for i in 1..=1000 {
        assert!(d.queue_motion([x + f64::from(i) * 0.05, y - 20.]));
    }
    assert_eq!(d.editor.preview().unwrap().xyz, owner[0].xyz);
    d.release_at(Instant::now());
    let p = d.editor.preview().unwrap();
    let camera = solve_camera3d(Demo::camera()).unwrap();
    let [px, py, _] = Demo::project(&camera, PhysicalSize::new(960, 720), p.xyz).unwrap();
    assert!((px - x - 50.).abs() < 1e-8 && (py - y + 20.).abs() < 1e-8);
    assert_eq!(d.owner, owner);
    let s = d.motion.stats();
    assert_eq!((s.inputs, s.coalesced, s.consumed), (1000, 999, 1));
    assert!(!d.flush_motion());
}
#[test]
fn cancelled_motion_is_not_replayed_into_new_drag() {
    let mut d = Demo::new();
    start(&mut d, [0., 0.]);
    d.queue_motion([0., 0.]);
    d.cancel();
    start(&mut d, [0., 0.]);
    assert!(!d.flush_motion());
    assert_eq!(d.editor.preview().unwrap().xyz, d.owner[0].xyz);
    assert_eq!(d.motion.stats().discarded, 1);
}
#[test]
fn bounded_owner_queue_rejects_ninth_and_recovers_after_drain() {
    let mut d = Demo::new();
    let now = Instant::now();
    for _ in 0..REPLY_CAPACITY {
        start(&mut d, [10., 20.]);
        d.release_at(now);
        d.cancel();
    }
    assert_eq!(d.replies.len(), REPLY_CAPACITY);
    start(&mut d, [30., 40.]);
    d.release_at(now);
    assert!(!d.active());
    assert_eq!(d.replies.len(), REPLY_CAPACITY);
    assert_eq!((d.queue_peak, d.queue_rejected), (REPLY_CAPACITY, 1));
    assert!(!d.tick(now + DELAY));
    assert_eq!(d.next_deadline(), None);
    start(&mut d, [10., 20.]);
    d.release_at(now + DELAY);
    assert!(d.tick(now + DELAY + DELAY));
    assert_eq!(d.status, "Accepted");
}
#[test]
fn ignored_reply_does_not_request_a_frame() {
    let mut d = Demo::new();
    let now = Instant::now();
    start(&mut d, [10., 20.]);
    d.release_at(now);
    d.cancel();
    let mut gate = crate::scheduling::FrameGate::default();
    gate.frame_started();
    gate.frame_finished(now, true);
    if d.tick(now + DELAY) {
        gate.mark_dirty();
    }
    let plan = gate.plan(now + DELAY, false, d.next_deadline());
    assert!(!plan.request_redraw);
    assert_eq!(plan.wake_at, None);
}
#[test]
fn deadline_order_is_safe_for_injected_nonmonotonic_times() {
    let mut d = Demo::new();
    let now = Instant::now();
    start(&mut d, [10., 20.]);
    d.release_at(now + Duration::from_secs(1));
    d.cancel();
    start(&mut d, [30., 40.]);
    d.release_at(now);
    assert_eq!(d.next_deadline(), Some(now + DELAY));
    assert!(d.tick(now + DELAY));
    assert_eq!(d.status, "Accepted");
    assert!(!d.tick(now + Duration::from_secs(1) + DELAY));
    assert_eq!(d.next_deadline(), None);
}
#[test]
fn delayed_corrected_ack_preserves_owner_until_due() {
    let mut d = Demo::new();
    d.mode = OwnerMode::Correct;
    let old = d.owner.clone();
    start(&mut d, [40., -50.]);
    let now = Instant::now();
    d.release_at(now);
    assert_eq!(d.editor.phase(), Phase::Pending);
    assert_eq!(d.owner, old);
    assert!(!d.tick(now + DELAY - Duration::from_nanos(1)));
    assert_eq!(d.owner, old);
    assert!(d.tick(now + DELAY));
    assert_eq!(d.status, "Corrected");
    assert_eq!(d.owner[0].xyz[2], 0.);
    assert_ne!(d.owner[0].xyz, old[0].xyz);
    assert_eq!(d.owner[1..], old[1..]);
}
#[test]
fn delayed_reject_restores_display() {
    let mut d = Demo::new();
    let old = d.owner.clone();
    d.mode = OwnerMode::Reject;
    start(&mut d, [50., 60.]);
    let now = Instant::now();
    d.release_at(now);
    assert!(d.tick(now + DELAY));
    assert_eq!(d.status, "Rejected");
    assert_eq!(d.owner, old);
    assert_eq!(d.display(), old.iter().map(|s| s.xyz).collect::<Vec<_>>());
}
#[test]
fn late_reply_cannot_clear_new_pending_edit() {
    let mut d = Demo::new();
    let now = Instant::now();
    start(&mut d, [20., 30.]);
    d.release_at(now);
    let old_request = d.editor.preview().unwrap().request;
    d.cancel();
    start(&mut d, [40., 50.]);
    d.release_at(now + Duration::from_millis(100));
    let new = d.editor.preview().unwrap();
    assert_ne!(old_request, new.request);
    assert!(!d.tick(now + DELAY));
    assert_eq!(d.editor.preview(), Some(new));
    assert!(d.tick(now + DELAY + Duration::from_millis(100)));
    assert_eq!(d.status, "Accepted");
}
#[test]
fn external_owner_update_cancels_preview_and_ignores_late_result() {
    let mut d = Demo::new();
    let now = Instant::now();
    start(&mut d, [20., 30.]);
    d.release_at(now);
    d.external_update();
    let expected = d.owner.clone();
    assert!(!d.active());
    assert!(!d.tick(now + DELAY));
    assert_eq!(d.owner, expected);
}
#[test]
fn projected_overlap_uses_renderer_order_and_cycles() {
    let mut d = Demo::new();
    let request = Demo::camera();
    let size = PhysicalSize::new(960, 720);
    d.overlap(request);
    let camera = solve_camera3d(request).unwrap();
    let [x, y, _] = Demo::project(&camera, size, d.owner[0].xyz).unwrap();
    let [cx, cy, _] = Demo::project(&camera, size, d.owner[2].xyz).unwrap();
    assert!((x - cx).abs() < 1e-8 && (y - cy).abs() < 1e-8);
    d.hover(request, size, [x, y]);
    let first = d.candidates.selected().unwrap();
    let mut order = DepthOrder::new(d.owner.iter().map(|s| s.xyz).collect()).unwrap();
    order.update(&camera).unwrap();
    let expected = order
        .indices()
        .iter()
        .rev()
        .map(|&i| d.owner[i as usize].id)
        .find(|id| [41, 43].contains(id))
        .unwrap();
    assert_eq!(first, expected);
    d.cycle();
    let next = d.candidates.selected().unwrap();
    assert_ne!(next, first);
    d.press(request, size, [x, y]).unwrap();
    assert_eq!(d.editor.preview().unwrap().base.id, next);
    let owner = d.owner.clone();
    d.motion([x + 50., y]);
    assert_eq!(d.owner, owner);
    let selected = d.owner.iter().position(|s| s.id == next).unwrap();
    assert_ne!(d.display()[selected], owner[selected].xyz);
    for i in 0..3 {
        if i != selected {
            assert_eq!(d.display()[i], owner[i].xyz);
        }
    }
}
#[test]
fn view_change_invalidates_cycled_selection() {
    let mut d = Demo::new();
    let request = Demo::camera();
    let size = PhysicalSize::new(960, 720);
    d.overlap(request);
    let camera = solve_camera3d(request).unwrap();
    let [x, y, _] = Demo::project(&camera, size, d.owner[0].xyz).unwrap();
    d.hover(request, size, [x, y]);
    let top = d.candidates.selected();
    d.cycle();
    assert_ne!(d.candidates.selected(), top);
    // New physical viewport rebuilds candidates, even with an unchanged pointer.
    d.hover(request, PhysicalSize::new(961, 720), [x, y]);
    assert_eq!(d.candidates.selected(), top);
}
#[test]
fn overlap_order_across_rotated_views_and_equal_depths() {
    for (azim, elev) in [(-65., 26.), (35., -20.), (170., 70.)] {
        let mut d = Demo::new();
        let mut request = Demo::camera();
        request.azim_deg = azim;
        request.elev_deg = elev;
        let size = PhysicalSize::new(960, 720);
        d.overlap(request);
        let camera = solve_camera3d(request).unwrap();
        for equal_depth in [false, true] {
            if equal_depth {
                d.install_owner(Snapshot {
                    xyz: d.owner[0].xyz,
                    revision: d.owner[2].revision + 1,
                    ..d.owner[2]
                });
            }
            let [x, y, _] = Demo::project(&camera, size, d.owner[0].xyz).unwrap();
            d.hover(request, size, [x, y]);
            let mut order = DepthOrder::new(d.owner.iter().map(|s| s.xyz).collect()).unwrap();
            order.update(&camera).unwrap();
            let expected = order
                .indices()
                .iter()
                .rev()
                .map(|&i| d.owner[i as usize].id)
                .find(|id| [41, 43].contains(id))
                .unwrap();
            assert_eq!(d.selected(), Some(expected));
            if equal_depth {
                assert_eq!(expected, 41);
            }
        }
    }
}
#[test]
fn pending_capture_blocks_repick_and_motion() {
    let mut d = Demo::new();
    start(&mut d, [20., 30.]);
    let now = Instant::now();
    d.release_at(now);
    let preview = d.editor.preview();
    assert!(d.active());
    assert!(!d.dragging());
    d.motion([0., 0.]);
    assert!(
        d.press(Demo::camera(), PhysicalSize::new(960, 720), [0., 0.])
            .is_none()
    );
    assert_eq!(d.editor.preview(), preview);
}
#[test]
fn skipped_frame_does_not_restart_timed_smoke() {
    let mut d = Demo::new();
    let request = Demo::camera();
    let size = PhysicalSize::new(960, 720);
    d.begin_timed_smoke(request, size);
    let p = d.editor.preview();
    d.begin_timed_smoke(request, size);
    assert_eq!(d.editor.preview(), p);
    assert_eq!(d.replies.len(), 1);
    assert!(d.tick(d.next_deadline().unwrap()));
    assert!(d.timed_finished());
    d.begin_timed_smoke(request, size);
    assert!(!d.active());
}
#[test]
fn host_cancellation_clears_capture_and_candidates() {
    for pending in [false, true] {
        let mut d = Demo::new();
        start(&mut d, [20., 30.]);
        if pending {
            d.release_at(Instant::now());
        }
        d.cancel();
        assert!(!d.active());
        assert!(!d.dragging());
        assert!(d.hover_stamp.is_none());
        assert_eq!(d.selected(), None);
        assert_eq!(
            d.display(),
            d.owner.iter().map(|s| s.xyz).collect::<Vec<_>>()
        );
    }
}
#[test]
fn moving_mouse_up_moves_rendered_point_up() {
    let request = Demo::camera();
    let camera = solve_camera3d(request).unwrap();
    let size = PhysicalSize::new(960, 720);
    let rendered = |xyz| {
        let [x, y, _, w] = camera.project_homogeneous(xyz).unwrap();
        [(8. * x / w + 1.) * 480., (1. - 8. * y / w) * 360.]
    };
    let mut d = Demo::new();
    d.owner[0].xyz[2] = 0.8;
    let [x, y] = rendered(d.owner[0].xyz);
    assert!((y - 360.).abs() > 14.);
    d.press(request, size, [x, y]).unwrap();
    d.motion([x, y - 50.]);
    let [px, py] = rendered(d.display()[0]);
    assert!((px - x).abs() < 1e-8 && (py - y + 50.).abs() < 1e-8);
}

#[test]
fn shared_line_slots_follow_only_registered_identity() {
    let mut d = Demo::new();
    d.owner[2].xyz = d.owner[0].xyz;
    let moved = [0.1, 0.2, 0.3];
    assert!(d.editor.begin(d.owner[2]));
    assert!(d.editor.motion(moved));
    assert_eq!(d.display_line(), d.line_base);
    d.cancel();

    d.refs.remove(42);
    d.refs.replace(41, &[line_ref(0), line_ref(1)]).unwrap();
    d.install_owner(d.owner[0]);
    let baseline = d.line_base;
    assert!(d.editor.begin(d.owner[0]));
    assert!(d.editor.motion(moved));
    assert_eq!(d.display_line(), [moved; 2]);
    assert_eq!(d.line_base, baseline);
    assert_eq!(d.display()[2], d.owner[2].xyz);

    let now = Instant::now();
    d.mode(false);
    d.release_at(now);
    assert_eq!(d.display_line(), [moved; 2]);
    assert!(d.tick(now + DELAY));
    assert_eq!(d.display_line(), baseline);

    d.mode(true);
    assert!(d.editor.begin(d.owner[0]));
    assert!(d.editor.motion(moved));
    d.release_at(now + DELAY);
    assert!(d.tick(now + DELAY * 2));
    assert_eq!(d.line_base, [moved; 2]);

    assert!(d.editor.begin(d.owner[0]));
    assert!(d.editor.motion([0.4; 3]));
    d.release_at(now + DELAY * 2);
    d.cancel();
    assert!(!d.tick(now + DELAY * 3));
    assert_eq!(d.display_line(), [moved; 2]);

    d.refs.remove(41);
    d.external_update();
    assert_ne!(d.owner[0].xyz, moved);
    assert!(d.editor.begin(d.owner[0]));
    assert!(d.editor.motion([0.5; 3]));
    assert_eq!(d.display_line(), [moved; 2]);
}

#[test]
fn external_owner_snapshot_updates_registered_baseline() {
    let mut d = Demo::new();
    let fixed = d.line_base[1];
    d.external_update();
    assert_eq!(d.display_line(), [d.owner[0].xyz, fixed]);
}

#[test]
fn pointer_changes_reuse_projection_and_owner_update_invalidates() {
    let mut d = Demo::with_count(10_000, Picker::Tiles(32));
    let size = PhysicalSize::new(960, 720);
    d.hover(Demo::camera(), size, [400., 300.]);
    assert_eq!(d.projection_builds, 1);
    d.hover(Demo::camera(), size, [420., 300.]);
    assert_eq!(d.projection_builds, 1);
    d.external_update();
    d.hover(Demo::camera(), size, [420., 300.]);
    assert_eq!(d.projection_builds, 2);
    d.hover(Demo::camera(), PhysicalSize::new(961, 720), [420., 300.]);
    assert_eq!(d.projection_builds, 3);
}

#[test]
fn replacement_is_transactional_and_old_reply_cannot_mutate_reordered_scene() {
    let mut d = Demo::new();
    start(&mut d, [10., 20.]);
    let now = Instant::now();
    d.release_at(now);
    let pending = d.editor.preview();
    let old = d.owner.clone();
    let mut invalid = old.clone();
    invalid[1] = invalid[0];
    assert!(
        d.replace_scene(invalid, |_| panic!("invalid input reached renderer"))
            .is_err()
    );
    let mut nonfinite = old.clone();
    nonfinite[0].xyz[0] = f64::NAN;
    assert!(
        d.replace_scene(nonfinite, |_| panic!("nonfinite input reached renderer"))
            .is_err()
    );
    let mut next = old.clone();
    next.swap(0, 2);
    assert!(
        d.replace_scene(next.clone(), |_| Err(RenderError::InvalidSize))
            .is_err()
    );
    assert_eq!(d.owner, old);
    assert_eq!(d.editor.preview(), pending);
    assert_eq!(d.refs.link_count(), 2);
    let baseline = d.line_base;
    d.replace_scene(next.clone(), |points| {
        assert_eq!(points[0].xyz, old[2].xyz);
        Ok(())
    })
    .unwrap();
    assert_eq!(d.slots[&41], 2);
    assert!(!d.active());
    assert!(d.projection.is_none());
    assert_eq!(d.refs.link_count(), 0);
    assert_eq!(d.line_base, baseline);
    assert!(d.editor.begin(next[2]));
    let new_edit = d.editor.preview();
    assert!(!d.tick(now + DELAY));
    assert_eq!(d.editor.preview(), new_edit);
    assert_eq!(d.owner, next);
}

#[test]
fn replacement_does_not_readmit_retired_ids() {
    let mut d = Demo::new();
    let old = d.owner.clone();
    let next = vec![old[0], Snapshot { id: 100, ..old[1] }];
    d.replace_scene(next.clone(), |_| Ok(())).unwrap();
    assert!(
        d.replace_scene(old, |_| panic!("retired ID reached renderer"))
            .is_err()
    );
    assert_eq!(d.owner, next);
}
