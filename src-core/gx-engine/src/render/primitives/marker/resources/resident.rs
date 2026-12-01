//! Committed and pending facts for one collection.
//!
//! A collection has exactly one *committed* record, describing what a
//! completed submission actually put on the GPU, and at most one *pending*
//! record, describing what the current frame asked to upload. Only
//! [`Facts::commit`] promotes pending to committed, and only the frame that
//! staged the pending record can do so. A late commit or abort from an older
//! frame therefore finds no record of its own and changes nothing.
//!
//! # What a frame compares
//!
//! Every upload decision compares the incoming facts against the **committed**
//! record. Comparing against pending would make an equal-length data change
//! look resident, because pending already carries the new revision.

use std::collections::HashMap;

use super::super::descriptor::{CollectionUniform, InstanceDescriptor};
use crate::render::core::memory::upload::FrameToken;

/// Everything one collection's GPU residency depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CommittedFacts {
    /// Slot generation the facts were recorded for.
    pub(crate) generation: u64,
    /// Point-list revision the point buffer holds.
    pub(crate) data_revision: u64,
    /// Style revision the descriptor holds.
    pub(crate) style_revision: u64,
    /// Shape/size revision the descriptor holds.
    pub(crate) shape_revision: u64,
    pub(crate) glyph_revision: u64,
    pub(crate) glyph_base: u32,
    /// First point index the point range starts at.
    pub(crate) point_base: u32,
    /// Number of points the range holds.
    pub(crate) point_count: u32,
    /// Descriptor bytes the GPU holds.
    pub(crate) descriptor: InstanceDescriptor,
    /// Uniform bytes the GPU holds.
    pub(crate) uniform: CollectionUniform,
}

/// One collection's committed record and the frame staging a replacement.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Facts {
    committed: Option<CommittedFacts>,
    pending: Option<(FrameToken, CommittedFacts)>,
}

impl Facts {
    /// What a completed submission put on the GPU, if anything.
    pub(crate) fn committed(&self) -> Option<&CommittedFacts> {
        self.committed.as_ref()
    }

    /// Record the facts the frame owning `token` will upload.
    ///
    /// The committed record is left alone: it still describes the GPU until a
    /// commit confirms the replacement.
    pub(crate) fn stage(&mut self, token: FrameToken, facts: CommittedFacts) {
        self.pending = Some((token, facts));
    }

    /// Publish the pending facts, if `token` staged them.
    pub(crate) fn commit(&mut self, token: FrameToken) {
        if let Some((staged, facts)) = self.pending
            && staged == token
        {
            self.committed = Some(facts);
            self.pending = None;
        }
    }

    /// Drop the pending facts and distrust the committed ones.
    ///
    /// An aborted frame means the encoder was never submitted, so the buffer
    /// contents are unknown. Clearing the committed record forces the next
    /// prepare to re-upload instead of trusting bytes the GPU may not hold.
    pub(crate) fn abort(&mut self, token: FrameToken) {
        if let Some((staged, _)) = self.pending
            && staged == token
        {
            self.pending = None;
            self.committed = None;
        }
    }
}

/// Every collection's facts, keyed by `(scene owner, slot)`.
#[derive(Debug, Default)]
pub(crate) struct Ledger {
    entries: HashMap<(u64, u32), Facts>,
}

impl Ledger {
    /// Frame layouts reuse physical ranges. Forget inactive owners before a
    /// different collection can overwrite their ranges, including descriptors.
    pub(crate) fn retain_visible(&mut self, owner: u64, slots: &[bool]) {
        self.entries.retain(|(entry_owner, slot), _| {
            *entry_owner == owner && slots.get(*slot as usize).copied().unwrap_or(false)
        });
    }

    /// An abandoned encoder may have queued direct uploads before publication.
    /// Distrust all current range owners, including not-yet-staged collections.
    pub(crate) fn invalidate(&mut self) {
        self.entries.clear();
    }
    /// Facts for one collection, creating an empty record on first use.
    pub(crate) fn entry(&mut self, key: (u64, u32)) -> &mut Facts {
        self.entries.entry(key).or_default()
    }

    /// Facts for one collection without creating a record.
    pub(crate) fn get(&self, key: &(u64, u32)) -> Option<&Facts> {
        self.entries.get(key)
    }

    /// Drop a collection whose slot generation moved.
    pub(crate) fn forget(&mut self, key: &(u64, u32)) {
        self.entries.remove(key);
    }

    /// Publish every pending record staged by `token`.
    pub(crate) fn commit(&mut self, token: FrameToken) {
        for facts in self.entries.values_mut() {
            facts.commit(token);
        }
    }

    /// Abort every pending record staged by `token`.
    pub(crate) fn abort(&mut self, token: FrameToken) {
        for facts in self.entries.values_mut() {
            facts.abort(token);
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{CommittedFacts, Facts};
    use crate::render::core::memory::upload::FrameToken;

    fn facts(revision: u64, count: u32) -> CommittedFacts {
        CommittedFacts {
            generation: 0,
            data_revision: revision,
            glyph_revision: 0,
            glyph_base: 0,
            style_revision: 0,
            shape_revision: 0,
            point_base: 0,
            point_count: count,
            descriptor: Default::default(),
            uniform: Default::default(),
        }
    }

    fn token(raw: u64) -> FrameToken {
        FrameToken::new(raw)
    }

    #[test]
    fn staging_leaves_the_committed_record_alone() {
        let mut record = Facts::default();
        record.stage(token(1), facts(1, 3));
        record.commit(token(1));
        assert_eq!(record.committed().expect("committed").data_revision, 1);
        record.stage(token(2), facts(2, 3));
        assert_eq!(record.committed().expect("committed").data_revision, 1);
        assert!(record.pending.is_some());
    }

    #[test]
    fn an_equal_length_change_still_compares_against_committed() {
        let mut record = Facts::default();
        record.stage(token(1), facts(1, 3));
        record.commit(token(1));
        // Same point count, new revision: the committed record is stale.
        record.stage(token(2), facts(2, 3));
        let committed = record.committed().expect("committed");
        assert_ne!(committed.data_revision, 2);
        assert_eq!(committed.point_count, 3);
    }

    #[test]
    fn a_late_commit_from_an_older_frame_is_ignored() {
        let mut record = Facts::default();
        record.stage(token(1), facts(1, 3));
        record.commit(token(1));
        record.stage(token(2), facts(2, 3));
        record.commit(token(1));
        assert_eq!(record.committed().expect("committed").data_revision, 1);
        assert!(record.pending.is_some());
        record.commit(token(2));
        assert_eq!(record.committed().expect("committed").data_revision, 2);
    }

    #[test]
    fn abort_drops_pending_and_distrusts_committed() {
        let mut record = Facts::default();
        record.stage(token(1), facts(1, 3));
        record.commit(token(1));
        record.stage(token(2), facts(2, 3));
        record.abort(token(2));
        assert!(record.committed().is_none());
        assert!(record.pending.is_none());
    }

    #[test]
    fn a_late_abort_does_not_touch_a_newer_frame() {
        let mut record = Facts::default();
        record.stage(token(2), facts(2, 3));
        record.abort(token(1));
        assert!(record.pending.is_some());
        record.commit(token(2));
        assert_eq!(record.committed().expect("committed").data_revision, 2);
    }
}

#[cfg(test)]
mod range_ownership_tests {
    use super::Ledger;

    #[test]
    fn a_hidden_collection_loses_its_claim_to_reusable_gpu_ranges() {
        let mut ledger = Ledger::default();
        ledger.entry((7, 0));
        ledger.entry((7, 1));
        ledger.entry((8, 0));
        ledger.retain_visible(7, &[false, true]);
        assert!(ledger.get(&(7, 0)).is_none());
        assert!(ledger.get(&(7, 1)).is_some());
        assert!(ledger.get(&(8, 0)).is_none());
        // A -> B -> A must not reuse A's old residency after B overwrote it.
        ledger.retain_visible(7, &[true, false]);
        assert!(ledger.get(&(7, 0)).is_none());
        assert!(ledger.get(&(7, 1)).is_none());
    }
}
