use super::{LineStore, StoreError};
use matplotlib_gx_core::model::{LineStyle, ModelError};

type TestResult = Result<(), StoreError>;

#[test]
fn create_moves_owned_points_and_starts_at_revision_zero() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let points = vec![[1.0, 2.0], [3.0, 4.0]];
    let allocation = points.as_ptr();
    let id = store.create(points, LineStyle::default())?;
    let line = store.get(id)?;
    assert_eq!(line.id().value(), id);
    assert_eq!(line.data().points().as_ptr(), allocation);
    assert_eq!(line.data().points(), &[[1.0, 2.0], [3.0, 4.0]]);
    assert_eq!(line.revisions().commit.value(), 0);
    assert_eq!(line.revisions().data.value(), 0);
    assert_eq!(line.revisions().style.value(), 0);
    assert_eq!(store.stats().live_points, 2);
    assert_eq!(store.stats().accepted_data_bytes, 32);
    Ok(())
}

#[test]
fn empty_singleton_and_nonfinite_input_are_preserved() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let empty = store.create(vec![], LineStyle::default())?;
    assert!(store.get(empty)?.data().points().is_empty());
    let singleton = store.create(vec![[2.0, 3.0]], LineStyle::default())?;
    assert_eq!(store.get(singleton)?.data().points(), &[[2.0, 3.0]]);
    let id = store.create(
        vec![[f64::NAN, 1.0], [f64::INFINITY, f64::NEG_INFINITY]],
        LineStyle::default(),
    )?;
    let points = store.get(id)?.data().points();
    assert!(points[0][0].is_nan());
    assert_eq!(points[1], [f64::INFINITY, f64::NEG_INFINITY]);
    assert_eq!(store.stats().live_points, 3);
    Ok(())
}

#[test]
fn style_updates_keep_allocation_and_data_revision() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[0.0, 1.0], [1.0, 2.0]], LineStyle::default())?;
    let allocation = store.get(id)?.data().points().as_ptr();
    let style = LineStyle {
        width_points: 4.0,
        ..LineStyle::default()
    };
    let revisions = store.update(id, 0, None, Some(style))?;
    assert_eq!(revisions.commit.value(), 1);
    assert_eq!(revisions.style.value(), 1);
    assert_eq!(revisions.data.value(), 0);
    assert_eq!(store.get(id)?.data().points().as_ptr(), allocation);
    assert_eq!(store.get(id)?.style(), style);
    assert_eq!(store.stats().accepted_data_bytes, 32);
    let unchanged = store.update(id, 1, None, Some(style))?;
    assert_eq!(unchanged, revisions);
    assert_eq!(store.update(id, 1, None, None)?, revisions);
    Ok(())
}

#[test]
fn same_value_data_replacement_advances_only_data_stamp() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[1.0, 2.0]], LineStyle::default())?;
    let revisions = store.update(id, 0, Some(vec![[1.0, 2.0]]), None)?;
    assert_eq!(revisions.commit.value(), 1);
    assert_eq!(revisions.data.value(), 1);
    assert_eq!(revisions.style.value(), 0);
    assert_eq!(store.stats().accepted_data_bytes, 32);
    assert_eq!(store.stats().live_points, 1);
    Ok(())
}

#[test]
fn stale_update_preserves_payload_style_and_counters() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[1.0, 2.0]], LineStyle::default())?;
    store.update(id, 0, Some(vec![[3.0, 4.0]]), None)?;
    let before = store.stats();
    let revisions = store.get(id)?.revisions();
    assert!(matches!(
        store.update(id, 0, Some(vec![[9.0, 9.0]]), Some(LineStyle { visible: false, ..LineStyle::default() })),
        Err(StoreError::Conflict { line, expected: 0, actual: 1 }) if line == id
    ));
    assert_eq!(store.stats(), before);
    assert_eq!(store.get(id)?.data().points(), &[[3.0, 4.0]]);
    assert_eq!(store.get(id)?.style(), LineStyle::default());
    assert_eq!(store.get(id)?.revisions(), revisions);
    // Even a no-op must reject a stale expected revision.
    assert!(matches!(
        store.update(id, 0, None, None),
        Err(StoreError::Conflict { .. })
    ));
    Ok(())
}

#[test]
fn invalid_model_style_cannot_commit_data_or_consume_identity() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[1.0, 2.0]], LineStyle::default())?;
    let before = store.stats();
    let bad_width = LineStyle {
        width_points: -1.0,
        ..LineStyle::default()
    };
    assert!(matches!(
        store.update(id, 0, Some(vec![[9.0, 9.0]]), Some(bad_width)),
        Err(StoreError::InvalidModel(ModelError::InvalidWidth { .. }))
    ));
    let bad_color = LineStyle {
        color: [f32::NAN, 0.0, 0.0, 1.0],
        ..LineStyle::default()
    };
    assert!(matches!(
        store.create(vec![], bad_color),
        Err(StoreError::InvalidModel(_))
    ));
    assert_eq!(store.stats(), before);
    assert_eq!(store.get(id)?.data().points(), &[[1.0, 2.0]]);
    assert_eq!(store.get(id)?.revisions().commit.value(), 0);
    let next = store.create(vec![], LineStyle::default())?;
    assert_eq!(next, id + 1);
    Ok(())
}

#[test]
fn replacement_quota_subtracts_the_old_line_and_failure_is_atomic() -> TestResult {
    let mut store = LineStore::new(Some(2), Some(3))?;
    let first = store.create(vec![[1.0, 1.0]; 2], LineStyle::default())?;
    let second = store.create(vec![[2.0, 2.0]], LineStyle::default())?;
    store.update(first, 0, Some(vec![[3.0, 3.0]; 2]), None)?;
    let before = store.stats();
    assert!(matches!(
        store.update(first, 1, Some(vec![[4.0, 4.0]; 3]), None),
        Err(StoreError::Quota {
            resource: "points",
            requested: 4,
            limit: 3
        })
    ));
    assert_eq!(store.stats(), before);
    assert_eq!(store.get(first)?.data().points(), &[[3.0, 3.0]; 2]);
    assert!(matches!(
        store.create(vec![], LineStyle::default()),
        Err(StoreError::Quota {
            resource: "lines",
            ..
        })
    ));
    assert!(store.remove(second)?);
    store.update(first, 1, Some(vec![[5.0, 5.0]; 3]), None)?;
    assert_eq!(store.stats().live_points, 3);
    Ok(())
}

#[test]
fn zero_budgets_are_explicit_and_none_does_not_restore_old_limits() -> TestResult {
    let mut no_lines = LineStore::new(Some(0), None)?;
    assert!(matches!(
        no_lines.create(vec![], LineStyle::default()),
        Err(StoreError::Quota {
            resource: "lines",
            ..
        })
    ));
    let mut no_points = LineStore::new(None, Some(0))?;
    no_points.create(vec![], LineStyle::default())?;
    assert!(matches!(
        no_points.create(vec![[0.0, 0.0]], LineStyle::default()),
        Err(StoreError::Quota {
            resource: "points",
            ..
        })
    ));
    let mut unlimited = LineStore::new(None, None)?;
    for _ in 0..1025 {
        unlimited.create(vec![], LineStyle::default())?;
    }
    assert_eq!(unlimited.stats().live_lines, 1025);
    // Preflight proves admission without requiring a large physical allocation.
    unlimited.preflight_create(1_000_001, LineStyle::default())?;
    Ok(())
}

#[test]
fn removals_do_not_reuse_ids_and_sessions_are_independent() -> TestResult {
    let mut a = LineStore::new(None, None)?;
    let mut b = LineStore::new(None, None)?;
    let old = a.create(vec![[1.0, 2.0]], LineStyle::default())?;
    let other = b.create(vec![[3.0, 4.0]], LineStyle::default())?;
    assert!(a.remove(old)?);
    assert!(!a.remove(old)?);
    assert!(matches!(a.get(old), Err(StoreError::UnknownLine(_))));
    assert!(matches!(
        a.update(old, 0, None, None),
        Err(StoreError::UnknownLine(_))
    ));
    let new = a.create(vec![], LineStyle::default())?;
    assert_ne!(old, new);
    assert_eq!(a.stats().live_points, 0);
    assert_eq!(a.stats().accepted_data_bytes, 16);
    assert_eq!(b.get(other)?.data().points(), &[[3.0, 4.0]]);
    Ok(())
}

#[test]
fn close_is_idempotent_releases_live_payload_and_cannot_reopen() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[1.0, 2.0]], LineStyle::default())?;
    store.close();
    let closed = store.stats();
    assert!(closed.closed);
    assert_eq!(closed.live_lines, 0);
    assert_eq!(closed.live_points, 0);
    assert_eq!(closed.accepted_data_bytes, 16);
    store.close();
    assert_eq!(store.stats(), closed);
    assert!(matches!(store.get(id), Err(StoreError::Closed)));
    assert!(matches!(
        store.create(vec![], LineStyle::default()),
        Err(StoreError::Closed)
    ));
    assert!(matches!(
        store.update(id, 0, None, None),
        Err(StoreError::Closed)
    ));
    assert!(matches!(store.remove(id), Err(StoreError::Closed)));
    assert!(matches!(
        store.preflight_create(0, LineStyle::default()),
        Err(StoreError::Closed)
    ));
    assert!(matches!(
        store.preflight_update(id, 0, None, None),
        Err(StoreError::Closed)
    ));
    Ok(())
}

#[test]
fn last_u64_id_is_valid_then_exhaustion_preserves_state() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    store.next_id = Some(u64::MAX);
    assert_eq!(store.create(vec![], LineStyle::default())?, u64::MAX);
    let before = store.stats();
    assert!(matches!(
        store.create(vec![], LineStyle::default()),
        Err(StoreError::Exhausted("line identity"))
    ));
    assert_eq!(store.stats(), before);
    assert!(store.remove(u64::MAX)?);
    assert!(matches!(
        store.create(vec![], LineStyle::default()),
        Err(StoreError::Exhausted("line identity"))
    ));
    Ok(())
}

#[test]
fn accepted_byte_overflow_cannot_mutate_data_or_consume_ids() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[1.0, 2.0]], LineStyle::default())?;
    store.accepted_data_bytes = u64::MAX - 15;
    let before = store.stats();
    assert!(matches!(
        store.create(vec![[5.0, 6.0]], LineStyle::default()),
        Err(StoreError::Exhausted("accepted data bytes"))
    ));
    assert!(matches!(
        store.update(id, 0, Some(vec![[7.0, 8.0]]), None),
        Err(StoreError::Exhausted("accepted data bytes"))
    ));
    assert_eq!(store.stats(), before);
    assert_eq!(store.get(id)?.data().points(), &[[1.0, 2.0]]);
    assert_eq!(store.get(id)?.revisions().commit.value(), 0);
    // Metadata-only changes are still legal when the byte counter is full.
    store.update(
        id,
        0,
        None,
        Some(LineStyle {
            visible: false,
            ..LineStyle::default()
        }),
    )?;
    assert_eq!(store.create(vec![], LineStyle::default())?, id + 1);
    Ok(())
}

#[test]
fn preflight_checks_overflow_without_allocating_or_changing_state() -> TestResult {
    let mut store = LineStore::new(None, None)?;
    let id = store.create(vec![[0.0, 0.0]], LineStyle::default())?;
    let before = store.stats();
    assert!(matches!(
        store.preflight_create(usize::MAX, LineStyle::default()),
        Err(StoreError::Exhausted(_))
    ));
    assert!(matches!(
        store.preflight_update(id, 0, Some(usize::MAX), None),
        Err(StoreError::Exhausted(_))
    ));
    assert_eq!(store.stats(), before);
    Ok(())
}
