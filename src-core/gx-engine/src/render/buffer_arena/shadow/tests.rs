//! Ownership and merge regressions for the point shadow.
//!
//! These run without a device: the shadow is a CPU mirror plus an ownership
//! map, so every rule that decides whether two writes may merge is testable
//! here.

use super::{ByteOwner, DirtyWindow, PointShadow};

const STRIDE: u64 = super::SHADOW_POINT_STRIDE;

fn shadow(points: u64) -> PointShadow {
    let mut shadow = PointShadow::default();
    shadow
        .rebuild(points, 1)
        .unwrap_or_else(|error| panic!("rebuild: {error:?}"));
    shadow
}

fn payload(points: u64, value: u8) -> Vec<u8> {
    vec![value; (points * STRIDE) as usize]
}

#[test]
fn a_fresh_shadow_owns_nothing() {
    let shadow = shadow(8);
    assert_eq!(shadow.capacity_points(), 8);
    assert_eq!(shadow.owner(0), Some(ByteOwner::Unowned));
    assert_eq!(shadow.owner(7), Some(ByteOwner::Unowned));
    assert!(shadow.dirty().is_empty());
}

#[test]
fn claiming_a_lease_marks_payload_pending_until_restored() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 4)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    assert_eq!(shadow.owner(0), Some(ByteOwner::Pending));
    assert_eq!(shadow.owner(3), Some(ByteOwner::Pending));
    assert_eq!(shadow.owner(4), Some(ByteOwner::Unowned));
    assert_eq!(shadow.payload(0, 4), Some(&[0_u8; 32][..]));
}

#[test]
fn writing_a_payload_marks_it_dirty_and_owned() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 4)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow
        .write_payload(0, 4, &payload(2, 7))
        .unwrap_or_else(|error| panic!("write: {error:?}"));
    assert_eq!(shadow.owner(0), Some(ByteOwner::Payload));
    assert_eq!(shadow.owner(1), Some(ByteOwner::Payload));
    assert_eq!(shadow.owner(2), Some(ByteOwner::Padding));
    assert_eq!(shadow.dirty(), &[DirtyWindow { offset: 0, len: 16 }]);
    assert_eq!(shadow.payload(0, 2), Some(&payload(2, 7)[..]));
}

#[test]
fn a_payload_that_exceeds_its_lease_is_rejected() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 2)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    assert!(shadow.write_payload(0, 2, &payload(3, 1)).is_err());
}

#[test]
fn a_payload_into_unowned_bytes_is_rejected() {
    let mut shadow = shadow(8);
    assert!(shadow.write_payload(0, 4, &payload(2, 1)).is_err());
}

#[test]
fn releasing_a_lease_returns_it_to_unowned() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 4)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow.release(0, 4);
    assert_eq!(shadow.owner(0), Some(ByteOwner::Unowned));
    assert_eq!(shadow.owner(3), Some(ByteOwner::Unowned));
}

#[test]
fn adjacent_windows_merge_into_one_span() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 8)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow.note_dirty(0, 16);
    shadow.note_dirty(16, 16);
    shadow.note_dirty(32, 16);
    shadow.merge_dirty();
    let merged = shadow.merged().to_vec();
    assert_eq!(merged, vec![DirtyWindow { offset: 0, len: 48 }]);
    assert_eq!(shadow.unowned_gap_bytes(), 0);
}

#[test]
fn an_unowned_gap_keeps_two_spans_and_is_counted() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 2)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow
        .claim(4, 2)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow.note_dirty(0, 16);
    shadow.note_dirty(32, 16);
    shadow.merge_dirty();
    let merged = shadow.merged().to_vec();
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0], DirtyWindow { offset: 0, len: 16 });
    assert_eq!(
        merged[1],
        DirtyWindow {
            offset: 32,
            len: 16
        }
    );
    assert_eq!(shadow.unowned_gap_bytes(), 16);
}

#[test]
fn a_released_range_blocks_a_merge_that_used_to_be_legal() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 8)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow.release(2, 2);
    shadow.note_dirty(0, 16);
    shadow.note_dirty(32, 16);
    shadow.merge_dirty();
    let merged = shadow.merged().to_vec();
    assert_eq!(merged.len(), 2);
    assert_eq!(shadow.unowned_gap_bytes(), 16);
}

#[test]
fn rebuilding_drops_every_owner_and_dirty_window() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 8)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow.note_dirty(0, 16);
    shadow
        .rebuild(16, 2)
        .unwrap_or_else(|error| panic!("rebuild: {error:?}"));
    assert_eq!(shadow.capacity_points(), 16);
    assert_eq!(shadow.generation(), 2);
    assert_eq!(shadow.owner(0), Some(ByteOwner::Unowned));
    assert!(shadow.dirty().is_empty());
    assert!(!shadow.matches(8, 1));
    assert!(shadow.matches(16, 2));
}

#[test]
fn span_bytes_reads_exactly_the_merged_range() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 4)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow
        .write_payload(0, 4, &payload(4, 9))
        .unwrap_or_else(|error| panic!("write: {error:?}"));
    shadow.merge_dirty();
    let merged = shadow.merged().to_vec();
    assert_eq!(merged.len(), 1);
    assert_eq!(shadow.span_bytes(&merged[0]), Some(&payload(4, 9)[..]));
}

#[test]
fn a_claim_past_the_mirrored_capacity_is_rejected() {
    let mut shadow = shadow(4);
    assert!(shadow.claim(2, 4).is_err());
}

#[test]
fn a_dense_frame_of_short_lines_merges_into_one_span() {
    let mut shadow = shadow(5000 * 2);
    for line in 0..5000_u64 {
        let offset = line * 2;
        shadow
            .claim(offset, 2)
            .unwrap_or_else(|error| panic!("claim: {error:?}"));
        shadow
            .write_payload(offset, 2, &payload(2, line as u8))
            .unwrap_or_else(|error| panic!("write: {error:?}"));
    }
    shadow.merge_dirty();
    let merged = shadow.merged().to_vec();
    assert_eq!(merged.len(), 1);
    assert_eq!(
        merged[0],
        DirtyWindow {
            offset: 0,
            len: 5000 * 2 * STRIDE
        }
    );
    assert_eq!(shadow.merged_spans(), 1);
    assert_eq!(shadow.unowned_gap_bytes(), 0);
}

#[test]
fn a_sparse_frame_keeps_one_span_per_owned_run() {
    let mut shadow = shadow(100 * 2);
    for line in (0..100_u64).step_by(10) {
        let offset = line * 2;
        shadow
            .claim(offset, 2)
            .unwrap_or_else(|error| panic!("claim: {error:?}"));
        shadow
            .write_payload(offset, 2, &payload(2, 7))
            .unwrap_or_else(|error| panic!("write: {error:?}"));
    }
    shadow.merge_dirty();
    let merged = shadow.merged().to_vec();
    assert_eq!(merged.len(), 10, "windows: {merged:?}");
    assert_eq!(shadow.merged_spans(), 10);
    assert_eq!(
        shadow.unowned_gap_bytes(),
        9 * 18 * STRIDE,
        "windows: {merged:?}"
    );
    for window in &merged {
        assert_eq!(window.len, 2 * STRIDE, "windows: {merged:?}");
    }
}

#[test]
fn merge_counters_reset_on_the_next_merge() {
    let mut shadow = shadow(8);
    shadow
        .claim(0, 8)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow.note_dirty(0, 16);
    shadow.note_dirty(32, 16);
    shadow.release(2, 2);
    shadow.merge_dirty();
    assert_eq!(shadow.merged().len(), 2);
    assert_eq!(shadow.unowned_gap_bytes(), 16);
    shadow
        .claim(2, 2)
        .unwrap_or_else(|error| panic!("claim: {error:?}"));
    shadow
        .write_payload(2, 2, &payload(2, 7))
        .unwrap_or_else(|error| panic!("shadow: {error:?}"));
    let _ = shadow.take_dirty();
    shadow.note_dirty(0, 16);
    shadow.note_dirty(32, 16);
    shadow.merge_dirty();
    let second = shadow.merged().to_vec();
    assert_eq!(second.len(), 1, "windows: {second:?}");
    assert_eq!(shadow.unowned_gap_bytes(), 0);
    assert_eq!(shadow.merged_spans(), 1);
}

#[test]
fn pending_live_payload_blocks_merge_after_shadow_rebuild() {
    let mut shadow = shadow(12);
    shadow
        .claim(0, 4)
        .unwrap_or_else(|error| panic!("shadow: {error:?}"));
    shadow
        .claim(4, 4)
        .unwrap_or_else(|error| panic!("shadow: {error:?}"));
    shadow
        .claim(8, 4)
        .unwrap_or_else(|error| panic!("shadow: {error:?}"));
    shadow
        .write_payload(0, 4, &payload(2, 3))
        .unwrap_or_else(|error| panic!("shadow: {error:?}"));
    shadow
        .write_payload(8, 4, &payload(2, 9))
        .unwrap_or_else(|error| panic!("shadow: {error:?}"));
    shadow.merge_dirty();
    assert_eq!(shadow.merged().len(), 2);
    assert_eq!(shadow.owner(4), Some(ByteOwner::Pending));
}
