use super::*;

fn source() -> Snapshot {
    Snapshot {
        id: 41,
        revision: 7,
        xyz: [0., 1., 2.],
    }
}
fn pending(e: &mut Editor) -> Proposal {
    assert!(e.begin(source()));
    assert!(e.motion([3., 4., 5.]));
    e.release().unwrap()
}
fn accepted(p: Proposal) -> Reply {
    Reply::Accept(Snapshot {
        revision: p.base.revision + 1,
        xyz: p.xyz,
        ..p.base
    })
}
#[test]
fn preview_pending_and_corrected_ack() {
    let mut e = Editor::default();
    let p = pending(&mut e);
    assert_eq!(e.phase(), Phase::Pending);
    assert_eq!(e.preview(), Some(p));
    assert!(!e.begin(source()));
    assert!(!e.motion([8.; 3]));
    assert!(e.release().is_none());
    let corrected = Snapshot {
        revision: 8,
        xyz: [3., 0., 5.],
        ..source()
    };
    assert_eq!(
        e.resolve(p.request, Some(source()), Reply::Accept(corrected)),
        Resolution::Accepted(corrected)
    );
    assert_eq!(source().xyz, [0., 1., 2.]);
    assert_eq!(e.phase(), Phase::Idle);
}
#[test]
fn rejection_and_duplicate_ack() {
    let mut e = Editor::default();
    let p = pending(&mut e);
    assert_eq!(
        e.resolve(p.request, Some(source()), Reply::Reject),
        Resolution::Rejected
    );
    assert_eq!(
        e.resolve(p.request, Some(source()), accepted(p)),
        Resolution::Ignored
    );
}
#[test]
fn stale_and_deleted_targets() {
    let mut e = Editor::default();
    let p = pending(&mut e);
    assert_eq!(
        e.resolve(
            p.request,
            Some(Snapshot {
                revision: 8,
                ..source()
            }),
            accepted(p)
        ),
        Resolution::Stale
    );
    let p = pending(&mut e);
    assert_eq!(e.resolve(p.request, None, accepted(p)), Resolution::Deleted);
    let p = pending(&mut e);
    assert_eq!(
        e.resolve(
            p.request,
            Some(Snapshot { id: 42, ..source() }),
            accepted(p)
        ),
        Resolution::Deleted
    );
}
#[test]
fn cancel_then_late_ack_preserves_new_edit() {
    let mut e = Editor::default();
    let old = pending(&mut e);
    e.cancel();
    let new = pending(&mut e);
    assert_ne!(old.request, new.request);
    assert_eq!(
        e.resolve(old.request, Some(source()), accepted(old)),
        Resolution::Ignored
    );
    assert_eq!(e.preview(), Some(new));
    assert_eq!(
        e.resolve(new.request, Some(source()), accepted(new)),
        Resolution::Accepted(match accepted(new) {
            Reply::Accept(s) => s,
            _ => unreachable!(),
        })
    );
}
#[test]
fn unknown_ack_during_drag_preserves_capture() {
    let mut e = Editor::default();
    assert!(e.begin(source()));
    assert_eq!(
        e.resolve(99, Some(source()), Reply::Reject),
        Resolution::Ignored
    );
    assert_eq!(e.phase(), Phase::Dragging);
    assert!(e.motion([2.; 3]));
}
#[test]
fn malformed_ack_cannot_commit() {
    let invalid = [
        Snapshot {
            id: 42,
            revision: 8,
            ..source()
        },
        source(),
        Snapshot {
            revision: 6,
            ..source()
        },
        Snapshot {
            revision: 8,
            xyz: [f64::NAN; 3],
            ..source()
        },
    ];
    for snapshot in invalid {
        let mut e = Editor::default();
        let p = pending(&mut e);
        assert_eq!(
            e.resolve(p.request, Some(source()), Reply::Accept(snapshot)),
            Resolution::Invalid
        );
        assert_eq!(e.phase(), Phase::Idle);
    }
}
#[test]
fn invalid_preview_and_exhausted_versions() {
    let mut e = Editor::default();
    assert!(!e.begin(Snapshot {
        xyz: [f64::INFINITY; 3],
        ..source()
    }));
    assert!(!e.begin(Snapshot {
        revision: u64::MAX,
        ..source()
    }));
    assert!(e.begin(source()));
    assert!(!e.motion([f64::NAN; 3]));
    assert_eq!(e.preview().unwrap().xyz, source().xyz);
}
#[test]
fn snapshot_change_cancels_drag_or_pending() {
    for release in [false, true] {
        let mut e = Editor::default();
        assert!(e.begin(source()));
        if release {
            e.release();
        }
        assert!(!e.invalidate(Some(source())));
        assert!(e.invalidate(Some(Snapshot {
            revision: 8,
            ..source()
        })));
        assert_eq!(e.phase(), Phase::Idle);
    }
    let mut e = Editor::default();
    pending(&mut e);
    assert!(e.invalidate(None));
}
#[test]
fn same_revision_with_changed_data_is_invalidated() {
    let mut e = Editor::default();
    let p = pending(&mut e);
    let changed = Snapshot {
        xyz: [4.; 3],
        ..source()
    };
    assert_eq!(
        e.resolve(p.request, Some(changed), accepted(p)),
        Resolution::Stale
    );
}
#[test]
fn candidate_order_is_data_identity_not_draw_slot() {
    let mut c = Candidates::new(&[41, 42, 43]);
    assert_eq!(c.selected(), Some(43));
    assert_eq!(c.cycle(), Some(42));
    assert_eq!(c.cycle(), Some(41));
    assert_eq!(c.cycle(), Some(43));
    assert_eq!(Candidates::new(&[43, 41, 42]).selected(), Some(42));
}
#[test]
fn empty_and_duplicate_candidates() {
    let mut c = Candidates::new(&[]);
    assert_eq!(c.selected(), None);
    assert_eq!(c.cycle(), None);
    let mut c = Candidates::new(&[41, 42, 41]);
    assert_eq!(c.selected(), Some(41));
    assert_eq!(c.cycle(), Some(42));
    assert_eq!(c.cycle(), Some(41));
}
