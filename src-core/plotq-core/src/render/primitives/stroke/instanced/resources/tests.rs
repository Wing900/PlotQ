//! Exercise the production residency ledger and descriptor packer directly.
use super::ledger::DescriptorLedger;
use crate::render::core::memory::upload::FrameToken;
type StageLedger = DescriptorLedger<u32>;

fn token(frame_id: u64) -> FrameToken {
    FrameToken::new(frame_id)
}

#[test]
fn staged_descriptors_are_not_resident_until_their_own_commit() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1, 2, 3]);
    assert!(!ledger.is_resident(&[1, 2, 3]));
    ledger.commit(token(4));
    assert!(ledger.is_resident(&[1, 2, 3]));
}

#[test]
fn only_the_matching_token_commits_a_staged_list() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1, 2, 3]);
    ledger.commit(token(5));
    assert!(!ledger.is_resident(&[1, 2, 3]));
    assert_eq!(ledger.pending_token, Some(token(4)));
    ledger.commit(token(4));
    assert!(ledger.is_resident(&[1, 2, 3]));
}

#[test]
fn late_commit_of_an_older_frame_keeps_the_newer_staged_list() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1, 2, 3]);
    ledger.stage(token(5), &[7, 8]);
    ledger.commit(token(4));
    assert_eq!(ledger.pending_token, Some(token(5)));
    assert_eq!(ledger.pending, vec![7, 8]);
    assert!(ledger.resident.is_empty());
    assert!(!ledger.is_resident(&[1, 2, 3]));
}

#[test]
fn late_abort_of_an_older_frame_keeps_the_newer_staged_list() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1, 2, 3]);
    ledger.stage(token(5), &[7, 8]);
    ledger.abort(token(4));
    assert_eq!(ledger.pending_token, Some(token(5)));
    assert_eq!(ledger.pending, vec![7, 8]);
    ledger.commit(token(5));
    assert!(ledger.is_resident(&[7, 8]));
}

#[test]
fn resident_tracks_the_last_committed_frame_across_a_revisit() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1]);
    ledger.commit(token(4));
    ledger.stage(token(5), &[2]);
    ledger.commit(token(5));
    assert!(ledger.is_resident(&[2]));
    ledger.stage(token(4), &[1]);
    assert!(!ledger.is_resident(&[2]));
    ledger.commit(token(4));
    assert!(ledger.is_resident(&[1]));
}

#[test]
fn abort_of_the_owning_token_clears_pending_and_residency() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1, 2, 3]);
    ledger.abort(token(4));
    assert_eq!(ledger.pending_token, None);
    assert!(ledger.pending.is_empty());
    assert!(!ledger.is_resident(&[1, 2, 3]));
}

#[test]
fn repeated_abort_of_the_same_token_is_a_no_op() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(4), &[1]);
    ledger.abort(token(4));
    ledger.stage(token(5), &[2]);
    ledger.abort(token(4));
    assert_eq!(ledger.pending_token, Some(token(5)));
    assert_eq!(ledger.pending, vec![2]);
}

#[test]
fn aborted_changed_data_does_not_restore_an_older_resident_identity() {
    let mut ledger = StageLedger::default();
    ledger.stage(token(1), &[1]);
    ledger.commit(token(1));
    ledger.stage(token(2), &[2]);
    ledger.abort(token(2));
    assert!(!ledger.is_resident(&[1]));
    assert!(!ledger.is_resident(&[2]));
}

#[test]
fn packing_reuses_its_buffer_and_drops_a_longer_frames_tail() {
    use super::super::descriptor::{INSTANCE_STRIDE_BYTES, InstanceDescriptor};
    let descriptor = InstanceDescriptor {
        point_base: 9,
        ..Default::default()
    };
    let mut packed = Vec::new();
    super::pack_descriptors(&[descriptor; 3], &mut packed);
    assert_eq!(packed.len(), 3 * INSTANCE_STRIDE_BYTES as usize);
    let capacity = packed.capacity();
    super::pack_descriptors(&[descriptor], &mut packed);
    assert_eq!(packed, descriptor.to_bytes());
    assert_eq!(packed.capacity(), capacity);
}
