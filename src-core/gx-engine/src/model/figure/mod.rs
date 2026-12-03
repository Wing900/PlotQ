//! Native Figure input ownership and immutable solve snapshots.
//!
//! This module stores declarations, not solver products. Solvers retain their
//! existing caches and key them by these domain stamps. Input updates and frame
//! acceptance are separate transactions: failed frames simply drop snapshots.

mod types;
pub use types::*;
pub mod cameras;
pub mod declarations;
pub mod scene_geometry;
pub mod scene_inputs;
pub mod scene_layout;

use super::Revision;
use std::collections::HashSet;
use std::sync::Arc;

struct Record<T> {
    kind: InputKind,
    input: Arc<T>,
    revisions: InputRevisions,
    consumed: InputRevisions,
}

struct Slot<T> {
    generation: u64,
    record: Option<Record<T>>,
}

/// Immutable input to one solve/query operation. Cloning payloads costs O(1).
pub struct SnapshotInput<T> {
    id: ViewId,
    kind: InputKind,
    input: Arc<T>,
    revisions: InputRevisions,
    pending: Domains,
}

impl<T> SnapshotInput<T> {
    /// Native object identity.
    pub fn id(&self) -> ViewId {
        self.id
    }
    /// View or shared-owner category.
    pub fn kind(&self) -> InputKind {
        self.kind
    }
    /// Read-only owned declaration; no mutable frontend memory is borrowed.
    pub fn input(&self) -> &T {
        &self.input
    }
    /// Domain stamps for existing solver cache keys.
    pub fn revisions(&self) -> InputRevisions {
        self.revisions
    }
    /// Domains not consumed by a previously accepted frame.
    pub fn pending(&self) -> Domains {
        self.pending
    }
}

/// A complete immutable declaration snapshot, including hidden live objects.
/// Query consumers may use it without accepting a render frame.
pub struct FigureSnapshot<T> {
    authority: Arc<()>,
    revision: Revision,
    inputs: Vec<SnapshotInput<T>>,
}

impl<T> FigureSnapshot<T> {
    /// Figure input revision observed at capture.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// Live inputs, including shared owners and hidden views.
    pub fn inputs(&self) -> &[SnapshotInput<T>] {
        &self.inputs
    }
    /// Query one exact generation without changing dirty state.
    pub fn get(&self, id: ViewId) -> Option<&SnapshotInput<T>> {
        self.inputs
            .binary_search_by_key(&id.slot, |entry| entry.id.slot)
            .ok()
            .map(|index| &self.inputs[index])
            .filter(|entry| entry.id == id)
    }
}

/// One actually consumed owner's domains. Hidden or deferred work is omitted.
#[derive(Clone, Copy, Debug)]
pub struct Consumption {
    /// Exact input identity from the snapshot.
    pub id: ViewId,
    /// Domains actually solved or reused after checking their dependency keys.
    pub domains: Domains,
}

/// One declaration replacement in an atomic multi-owner input batch.
pub struct InputUpdate<T> {
    /// Exact generation to replace.
    pub id: ViewId,
    /// Explicit changed domains.
    pub changes: Domains,
    /// New immutable declaration, moved into native ownership.
    pub input: T,
}

/// Structural and payload changes committed as one native input transaction.
pub enum InputMutation<T> {
    /// Allocate an owner identity and attach its initial declaration.
    Create {
        /// Immutable owner category for the new identity.
        kind: InputKind,
        /// Initial owned declaration.
        input: T,
    },
    /// Replace a currently live exact generation.
    Update(InputUpdate<T>),
    /// Remove a currently live exact generation.
    Remove(ViewId),
}

/// Result of an atomic structural batch.
pub struct BatchResult {
    /// One revision shared by all mutations.
    pub revision: Revision,
    /// Identities in the same order as the Create entries in the batch.
    pub created: Vec<ViewId>,
}

/// Bounded native input registry with generation-safe view/shared identities.
/// `T` is an application declaration enum; immutable payloads can themselves
/// contain Arc-owned data arrays, preserving O(1) snapshots for large datasets.
pub struct FigureInputs<T> {
    owner: u64,
    authority: Arc<()>,
    capacity: usize,
    slots: Vec<Slot<T>>,
    revision: Revision,
    accepted: Option<Revision>,
    closed: bool,
}

impl<T> FigureInputs<T> {
    /// Create a session; the caller allocates a nonzero unique Figure owner.
    /// One capacity bounds live objects plus tombstones across both owner kinds.
    pub fn new(owner: u64, capacity: usize) -> Result<Self, FigureInputError> {
        if owner == 0 || capacity == 0 || capacity > u32::MAX as usize {
            return Err(FigureInputError::Configuration);
        }
        Ok(Self {
            owner,
            authority: Arc::new(()),
            capacity,
            slots: Vec::new(),
            revision: Revision::default(),
            accepted: None,
            closed: false,
        })
    }

    /// Current committed input revision, independent of accepted render work.
    pub fn revision(&self) -> Revision {
        self.revision
    }
    /// Input revision of the last accepted frame, if any.
    pub fn accepted_revision(&self) -> Option<Revision> {
        self.accepted
    }
    /// Borrow a current declaration after owner/generation validation.
    /// This is a synchronous input query and never changes dirty state.
    pub fn input(&self, id: ViewId) -> Result<&T, FigureInputError> {
        Ok(&self.record(id)?.input)
    }
    /// Read current domain stamps and pending work without allocating a snapshot.
    pub fn status(&self, id: ViewId) -> Result<(InputRevisions, Domains), FigureInputError> {
        let record = self.record(id)?;
        Ok((record.revisions, record.revisions.dirty(record.consumed)))
    }
    /// Declare a view, initially dirty in every domain.
    pub fn create_view(
        &mut self,
        expected: Revision,
        input: T,
    ) -> Result<ViewId, FigureInputError> {
        self.create(expected, InputKind::View, input)
    }
    /// Declare an independently owned range/formatter/alignment group.
    pub fn create_shared(
        &mut self,
        expected: Revision,
        kind: SharedKind,
        input: T,
    ) -> Result<SharedOwnerId, FigureInputError> {
        self.create(expected, InputKind::Shared(kind), input)
            .map(SharedOwnerId)
    }

    fn create(
        &mut self,
        expected: Revision,
        kind: InputKind,
        input: T,
    ) -> Result<ViewId, FigureInputError> {
        let next = self.next(expected)?;
        let vacant = self
            .slots
            .iter()
            .position(|slot| slot.record.is_none() && slot.generation < u64::MAX);
        let index = match vacant {
            Some(index) => index,
            None if self.slots.len() < self.capacity => {
                self.slots
                    .try_reserve(1)
                    .map_err(|_| FigureInputError::Allocation)?;
                self.slots.len()
            }
            None => return Err(FigureInputError::Capacity),
        };
        let generation = vacant.map_or(1, |index| self.slots[index].generation + 1);
        let slot = Slot {
            generation,
            record: Some(Record {
                kind,
                input: Arc::new(input),
                revisions: InputRevisions([next.value(); 8]),
                consumed: InputRevisions::default(),
            }),
        };
        if index == self.slots.len() {
            self.slots.push(slot);
        } else {
            self.slots[index] = slot;
        }
        self.revision = next;
        Ok(ViewId {
            owner: self.owner,
            slot: index as u32,
            generation,
        })
    }

    /// Replace one immutable declaration and advance only declared domains.
    /// Data changes do not imply range changes: autoscale propagation belongs to
    /// the range solver after comparing native bounds against the shared owner.
    pub fn update(
        &mut self,
        expected: Revision,
        id: ViewId,
        changes: Domains,
        input: T,
    ) -> Result<Revision, FigureInputError> {
        let next = self.next(expected)?;
        self.record(id)?;
        if changes == Domains::NONE {
            return Err(FigureInputError::EmptyChange);
        }
        let record = self.slots[id.slot as usize]
            .record
            .as_mut()
            .ok_or(FigureInputError::Identity(id))?;
        record.input = Arc::new(input);
        for index in 0..8 {
            if changes.has_index(index) {
                record.revisions.0[index] = next.value();
            }
        }
        self.revision = next;
        Ok(next)
    }

    /// Retire one declaration. Existing snapshots retain its immutable payload;
    /// the slot can be reused only with a greater generation.
    pub fn remove(&mut self, expected: Revision, id: ViewId) -> Result<Revision, FigureInputError> {
        let next = self.next(expected)?;
        self.record(id)?;
        self.slots[id.slot as usize].record = None;
        self.revision = next;
        Ok(next)
    }

    /// Atomically replace several view/shared declarations at one input stamp.
    /// All identity/change checks finish before any payload or revision changes.
    /// An empty batch still validates the caller's expected revision.
    pub fn update_batch(
        &mut self,
        expected: Revision,
        updates: Vec<InputUpdate<T>>,
    ) -> Result<Revision, FigureInputError> {
        self.ensure_open()?;
        if expected != self.revision {
            return Err(FigureInputError::Conflict);
        }
        if updates.is_empty() {
            return Ok(self.revision);
        }
        let next = self.next(expected)?;
        let mut seen = HashSet::new();
        seen.try_reserve(updates.len())
            .map_err(|_| FigureInputError::Allocation)?;
        for update in &updates {
            self.record(update.id)?;
            if update.changes == Domains::NONE {
                return Err(FigureInputError::EmptyChange);
            }
            if !seen.insert(update.id) {
                return Err(FigureInputError::DuplicateUpdate);
            }
        }
        for update in updates {
            if let Some(record) = self.slots[update.id.slot as usize].record.as_mut() {
                record.input = Arc::new(update.input);
                for index in 0..8 {
                    if update.changes.has_index(index) {
                        record.revisions.0[index] = next.value();
                    }
                }
            }
        }
        self.revision = next;
        Ok(next)
    }

    /// Apply creation, replacement and removal atomically at one input stamp.
    /// Metadata and Arc handles are staged without copying array payloads. This
    /// structural path is O(registry capacity); update_batch remains the direct
    /// path for frequent data/style changes. Returned IDs publish only on success.
    pub fn apply_batch(
        &mut self,
        expected: Revision,
        mutations: Vec<InputMutation<T>>,
    ) -> Result<BatchResult, FigureInputError> {
        self.ensure_open()?;
        if expected != self.revision {
            return Err(FigureInputError::Conflict);
        }
        if mutations.is_empty() {
            return Ok(BatchResult {
                revision: expected,
                created: Vec::new(),
            });
        }
        let next = self.next(expected)?;
        let mut slots = Vec::new();
        slots
            .try_reserve(self.slots.len())
            .map_err(|_| FigureInputError::Allocation)?;
        for slot in &self.slots {
            slots.push(Slot {
                generation: slot.generation,
                record: slot.record.as_ref().map(|record| Record {
                    kind: record.kind,
                    input: Arc::clone(&record.input),
                    revisions: record.revisions,
                    consumed: record.consumed,
                }),
            });
        }
        let mut staged = Self {
            owner: self.owner,
            authority: Arc::clone(&self.authority),
            capacity: self.capacity,
            slots,
            revision: expected,
            accepted: self.accepted,
            closed: false,
        };
        let mut created = Vec::new();
        created
            .try_reserve(mutations.len())
            .map_err(|_| FigureInputError::Allocation)?;
        let mut seen = HashSet::new();
        seen.try_reserve(mutations.len())
            .map_err(|_| FigureInputError::Allocation)?;
        for mutation in mutations {
            // Every operation observes the batch's original stamp and writes next.
            staged.revision = expected;
            match mutation {
                InputMutation::Create { kind, input } => {
                    created.push(staged.create(expected, kind, input)?);
                }
                InputMutation::Update(update) => {
                    if !seen.insert(update.id) {
                        return Err(FigureInputError::DuplicateUpdate);
                    }
                    staged.update(expected, update.id, update.changes, update.input)?;
                }
                InputMutation::Remove(id) => {
                    if !seen.insert(id) {
                        return Err(FigureInputError::DuplicateUpdate);
                    }
                    staged.remove(expected, id)?;
                }
            }
        }
        self.slots = staged.slots;
        self.revision = next;
        Ok(BatchResult {
            revision: next,
            created,
        })
    }

    /// Capture input without changing accepted versions or dirty state.
    pub fn snapshot(&self) -> Result<FigureSnapshot<T>, FigureInputError> {
        self.ensure_open()?;
        let mut inputs = Vec::new();
        inputs
            .try_reserve(self.slots.len())
            .map_err(|_| FigureInputError::Allocation)?;
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(record) = &slot.record {
                inputs.push(SnapshotInput {
                    id: ViewId {
                        owner: self.owner,
                        slot: index as u32,
                        generation: slot.generation,
                    },
                    kind: record.kind,
                    input: Arc::clone(&record.input),
                    revisions: record.revisions,
                    pending: record.revisions.dirty(record.consumed),
                });
            }
        }
        Ok(FigureSnapshot {
            authority: Arc::clone(&self.authority),
            revision: self.revision,
            inputs,
        })
    }

    /// Validate and reserve acknowledgement metadata before backend submission.
    /// The returned guard exclusively borrows this input model until commit/drop,
    /// preventing a late mutation from invalidating a submitted transaction.
    pub fn prepare_accept(
        &mut self,
        snapshot: &FigureSnapshot<T>,
        consumed: &[Consumption],
    ) -> Result<PreparedAcceptance<'_, T>, FigureInputError> {
        self.ensure_open()?;
        if !Arc::ptr_eq(&self.authority, &snapshot.authority)
            || self
                .accepted
                .is_some_and(|revision| snapshot.revision < revision)
        {
            return Err(FigureInputError::Snapshot);
        }
        let mut seen = HashSet::new();
        seen.try_reserve(consumed.len())
            .map_err(|_| FigureInputError::Allocation)?;
        let mut updates = Vec::new();
        updates
            .try_reserve(consumed.len())
            .map_err(|_| FigureInputError::Allocation)?;
        for item in consumed {
            self.record(item.id)?;
            let source = snapshot
                .get(item.id)
                .ok_or(FigureInputError::Identity(item.id))?;
            if !seen.insert(item.id) {
                return Err(FigureInputError::DuplicateConsumption);
            }
            updates.push((item.id.slot as usize, source.revisions, item.domains));
        }
        Ok(PreparedAcceptance {
            model: self,
            revision: snapshot.revision,
            updates,
        })
    }

    /// Synchronous acknowledgement convenience for CPU-only consumers.
    /// GPU consumers use prepare_accept before submission and commit after it,
    /// ensuring no fallible work occurs beyond the submission boundary.
    pub fn accept(
        &mut self,
        snapshot: &FigureSnapshot<T>,
        consumed: &[Consumption],
    ) -> Result<(), FigureInputError> {
        self.prepare_accept(snapshot, consumed)?.commit();
        Ok(())
    }

    /// Release declarations and tombstones; outstanding snapshots remain valid
    /// read-only values but cannot publish to this closed session.
    pub fn close(&mut self) {
        self.slots = Vec::new();
        self.closed = true;
    }

    fn ensure_open(&self) -> Result<(), FigureInputError> {
        if self.closed {
            Err(FigureInputError::Closed)
        } else {
            Ok(())
        }
    }
    fn next(&self, expected: Revision) -> Result<Revision, FigureInputError> {
        self.ensure_open()?;
        if expected != self.revision {
            return Err(FigureInputError::Conflict);
        }
        self.revision
            .value()
            .checked_add(1)
            .map(Revision::from_committed)
            .ok_or(FigureInputError::Exhausted)
    }
    fn record(&self, id: ViewId) -> Result<&Record<T>, FigureInputError> {
        self.ensure_open()?;
        if id.owner != self.owner || id.generation == 0 {
            return Err(FigureInputError::Identity(id));
        }
        self.slots
            .get(id.slot as usize)
            .filter(|slot| slot.generation == id.generation)
            .and_then(|slot| slot.record.as_ref())
            .ok_or(FigureInputError::Identity(id))
    }
}

/// Prevalidated publication guard; dropping it preserves every dirty domain.
/// The exclusive model borrow makes the final commit allocation-free and
/// infallible. Backend failure or deferred submission must drop this guard.
#[must_use = "commit only after successful submission; drop on failure or defer"]
pub struct PreparedAcceptance<'a, T> {
    model: &'a mut FigureInputs<T>,
    revision: Revision,
    updates: Vec<(usize, InputRevisions, Domains)>,
}

impl<T> PreparedAcceptance<'_, T> {
    /// Publish exactly the consumed snapshot domain stamps after acceptance.
    /// Input revisions newer than the snapshot remain dirty.
    pub fn commit(self) {
        for (slot, revisions, domains) in self.updates {
            // Validation and the exclusive borrow guarantee this record remains live.
            if let Some(record) = self.model.slots[slot].record.as_mut() {
                for index in 0..8 {
                    if domains.has_index(index) {
                        record.consumed.0[index] = revisions.0[index];
                    }
                }
            }
        }
        self.model.accepted = Some(self.revision);
    }
}

#[cfg(test)]
mod tests;
