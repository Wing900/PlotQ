use super::MotionMailbox;
#[test]
fn burst_keeps_latest_and_one_consumption() {
    let mut m = MotionMailbox::default();
    for i in 0..1000 {
        assert!(m.push([f64::from(i), -f64::from(i)]));
    }
    assert_eq!(m.take(), Some([999., -999.]));
    assert_eq!(m.take(), None);
    let s = m.stats();
    assert_eq!(
        (s.inputs, s.coalesced, s.consumed, s.discarded),
        (1000, 999, 1, 0)
    );
}
#[test]
fn invalid_motion_preserves_latest() {
    let mut m = MotionMailbox::default();
    m.push([1., 2.]);
    assert!(!m.push([f64::NAN, 3.]));
    assert!(!m.push([1., f64::INFINITY]));
    assert_eq!(m.take(), Some([1., 2.]));
    assert_eq!(m.stats().inputs, 1);
}
#[test]
fn cancellation_cannot_replay_motion() {
    let mut m = MotionMailbox::default();
    m.push([1., 2.]);
    m.discard();
    m.discard();
    assert_eq!(m.take(), None);
    assert_eq!(m.stats().discarded, 1);
    m.push([3., 4.]);
    assert_eq!(m.take(), Some([3., 4.]));
}
