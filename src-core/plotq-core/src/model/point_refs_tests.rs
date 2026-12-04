use super::*;

const A: PointRef = PointRef {
    primitive: 9,
    kind: PointRefKind::Line3d,
    slot: 0,
};
const B: PointRef = PointRef {
    primitive: 2,
    kind: PointRefKind::Scatter3d,
    slot: 0,
};
const C: PointRef = PointRef { slot: 1, ..A };

#[test]
fn fanout_and_empty_replacement_release_claims() {
    let mut refs = PointRefs::new(2);
    assert!(refs.get(41).is_empty());
    assert_eq!(refs.replace(41, &[B, A]), Ok(()));
    assert_eq!(refs.get(41), &[B, A]);
    assert_eq!(refs.replace(41, &[B]), Ok(()));
    assert_eq!(refs.replace(42, &[A]), Ok(()));
    assert_eq!(refs.replace(41, &[]), Ok(()));
    assert_eq!(refs.link_count(), 1);
    refs.remove(42);
    refs.remove(42);
    assert_eq!(refs.link_count(), 0);
    assert_eq!(refs.replace(43, &[A, B]), Ok(()));
    refs.clear();
    assert!(refs.get(43).is_empty());
    assert_eq!(refs.replace(44, &[B, A]), Ok(()));
}

#[test]
fn rejected_replacements_leave_both_maps_unchanged() {
    let mut refs = PointRefs::new(2);
    assert_eq!(refs.replace(41, &[A]), Ok(()));
    assert_eq!(refs.replace(42, &[B]), Ok(()));
    for (attempt, error) in [
        (&[B][..], PointRefError::Claimed),
        (&[C, C], PointRefError::Budget),
        (&[A, C], PointRefError::Budget),
    ] {
        assert_eq!(refs.replace(41, attempt), Err(error));
        assert_eq!(refs.get(41), &[A]);
        assert_eq!(refs.get(42), &[B]);
        assert_eq!(refs.link_count(), 2);
    }
    refs.remove(42);
    assert_eq!(refs.replace(41, &[C, C]), Err(PointRefError::Duplicate));
    assert_eq!(refs.get(41), &[A]);
    assert_eq!(refs.replace(42, &[C]), Ok(()));
}
