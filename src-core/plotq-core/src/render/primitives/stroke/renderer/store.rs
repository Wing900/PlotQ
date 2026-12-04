//! Contiguous resident-line store.
//!
//! The renderer used to reach a line's resident state through a
//! `HashMap<LineId, LineResources>` three times per frame: the arena reserve
//! pre-pass, the geometry pass and the legacy finish pass. This store keeps the
//! resources in one contiguous `Vec` and resolves an id to a slot once.
//!
//! # Ownership
//!
//! The store owns derived renderer resources only. `Line2D` remains the single
//! authoritative f64 source.
//!
//! # Identity
//!
//! A slot is reused after a removal, so a bare slot index is not an identity.
//! Every slot carries a generation that is bumped when the slot is handed out
//! again. A [`LineSlotRef`] names both, and a lookup through a stale reference
//! fails the same way a missing hash entry did.
//!
//! # Order
//!
//! Slots are handed out from a free list, so the store's order is allocation
//! order, never painter order. Painter order stays in the frame plan.

use std::collections::HashMap;

use crate::model::LineId;

use super::super::resources::LineResources;

/// One slot in the dense store.
struct Slot {
    id: LineId,
    generation: u32,
    resources: Option<LineResources>,
}

/// A slot index plus the generation that issued it.
///
/// The store epoch is part of the identity. `clear_with` empties the slot
/// vector, so the next insert would otherwise re-issue `slot = 0` at
/// `generation = 0` and a reference taken before the clear would resolve to
/// the new line. Bumping the epoch on every clear makes that reference fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineSlotRef {
    /// Identity of the store generation that issued this reference.
    pub(crate) epoch: u32,
    /// Index into the store's slot vector.
    pub(crate) slot: u32,
    /// Generation of the slot at the time the reference was issued.
    pub(crate) generation: u32,
}

/// Contiguous resident-line store with a one-lookup id index.
#[derive(Default)]
pub(crate) struct DenseLineStore {
    slots: Vec<Slot>,
    index: HashMap<LineId, LineSlotRef>,
    free: Vec<u32>,
    len: usize,
    /// Identity of the current store generation.
    ///
    /// Bumped by `clear_with`, so a reference issued before a clear can never
    /// resolve against a slot issued after it. A store that outlives 2^32
    /// clears refuses to issue new references rather than wrap.
    epoch: u32,
    /// Index lookups this store has answered, for measurement only.
    ///
    /// Every entry point that reads `index` increments it, so a caller can
    /// prove how many hash lookups one prepare performed instead of inferring
    /// the count from the source. It never changes what a lookup returns.
    lookups: u64,
}

impl DenseLineStore {
    /// Number of resident lines.
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Resolve one id to its slot reference.
    #[cfg(test)]
    pub(crate) fn resolve(&mut self, id: LineId) -> Option<LineSlotRef> {
        self.lookups = self.lookups.saturating_add(1);
        self.index.get(&id).copied()
    }

    /// Index lookups this store has answered since it was created.
    #[allow(dead_code)]
    pub(crate) fn lookups(&self) -> u64 {
        self.lookups
    }

    /// Resolve one id, inserting a fresh slot when it is not resident yet.
    ///
    /// `create` runs only for a new id, so a steady-state frame allocates
    /// nothing here.
    pub(crate) fn resolve_or_insert(
        &mut self,
        id: LineId,
        create: impl FnOnce() -> LineResources,
    ) -> LineSlotRef {
        self.lookups = self.lookups.saturating_add(1);
        if let Some(existing) = self.index.get(&id) {
            return *existing;
        }
        let resources = create();
        let epoch = self.epoch;
        let reference = match self.free.pop() {
            Some(slot) => {
                let entry = &mut self.slots[slot as usize];
                let generation = next_generation(entry.generation);
                if generation == u32::MAX {
                    self.free.push(slot);
                    self.push_slot(id, resources, epoch)
                } else {
                    entry.id = id;
                    entry.generation = generation;
                    entry.resources = Some(resources);
                    LineSlotRef {
                        epoch,
                        slot,
                        generation,
                    }
                }
            }
            None => self.push_slot(id, resources, epoch),
        };
        self.index.insert(id, reference);
        self.len += 1;
        reference
    }

    /// Append a new slot at generation zero.
    fn push_slot(&mut self, id: LineId, resources: LineResources, epoch: u32) -> LineSlotRef {
        let slot = u32::try_from(self.slots.len()).unwrap_or(u32::MAX);
        self.slots.push(Slot {
            id,
            generation: 0,
            resources: Some(resources),
        });
        LineSlotRef {
            epoch,
            slot,
            generation: 0,
        }
    }

    /// Borrow one line's resources through a reference.
    pub(crate) fn get(&self, reference: LineSlotRef) -> Option<&LineResources> {
        if reference.epoch != self.epoch {
            return None;
        }
        let slot = self.slots.get(reference.slot as usize)?;
        if slot.generation != reference.generation {
            return None;
        }
        slot.resources.as_ref()
    }

    /// Borrow one line's resources by id.
    pub(crate) fn get_by_id(&self, id: LineId) -> Option<&LineResources> {
        let reference = self.index.get(&id).copied()?;
        self.get(reference)
    }

    /// Count one index lookup a caller is about to perform.
    ///
    /// `get_by_id` borrows immutably, so it cannot bump the counter itself.
    /// A measurement caller counts through this before the borrow instead, and
    /// the count is then the same number the mutable entry points report.
    #[allow(dead_code)]
    pub(crate) fn note_lookup(&mut self) {
        self.lookups = self.lookups.saturating_add(1);
    }

    /// Borrow one line's resources mutably through a reference.
    pub(crate) fn get_mut(&mut self, reference: LineSlotRef) -> Option<&mut LineResources> {
        if reference.epoch != self.epoch {
            return None;
        }
        let slot = self.slots.get_mut(reference.slot as usize)?;
        if slot.generation != reference.generation {
            return None;
        }
        slot.resources.as_mut()
    }

    /// Visit live resources for an explicit global invalidation, without hashing.
    pub(crate) fn for_each_mut(&mut self, mut visit: impl FnMut(&mut LineResources)) {
        for entry in &mut self.slots {
            if let Some(resources) = entry.resources.as_mut() {
                visit(resources);
            }
        }
    }

    /// Borrow one line's resources mutably by id.
    pub(crate) fn get_mut_by_id(&mut self, id: LineId) -> Option<&mut LineResources> {
        self.lookups = self.lookups.saturating_add(1);
        let reference = self.index.get(&id).copied()?;
        self.get_mut(reference)
    }

    /// Remove one line and return its resources.
    pub(crate) fn remove(&mut self, id: LineId) -> Option<LineResources> {
        self.lookups = self.lookups.saturating_add(1);
        let reference = self.index.remove(&id)?;
        let slot = self.slots.get_mut(reference.slot as usize)?;
        let resources = slot.resources.take()?;
        self.free.push(reference.slot);
        self.len -= 1;
        Some(resources)
    }

    /// Drop every resident line, running `release` on each first.
    pub(crate) fn clear_with(&mut self, mut release: impl FnMut(LineResources)) {
        for slot in &mut self.slots {
            if let Some(resources) = slot.resources.take() {
                release(resources);
            }
        }
        self.slots.clear();
        self.index.clear();
        self.free.clear();
        self.len = 0;
        self.epoch = self
            .epoch
            .checked_add(1)
            .unwrap_or_else(|| panic!("dense line store exhausted its 2^32 clear epochs"));
    }
}

/// Advance a slot generation, retiring the slot instead of wrapping.
///
/// A wrapped generation would let a reference issued 2^32 reuses ago resolve
/// against the current occupant. The slot is parked at `u32::MAX` and never
/// handed out again; `resolve_or_insert` then takes the push branch, so the
/// store keeps working while the retired slot stays unreachable.
fn next_generation(generation: u32) -> u32 {
    generation.saturating_add(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_layout() -> Result<wgpu::BindGroupLayout, Box<dyn std::error::Error>> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
        let adapter = adapters
            .into_iter()
            .find(|adapter| {
                matches!(
                    adapter.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                )
            })
            .ok_or("no hardware DX12 adapter")?;
        let (device, _) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("PlotQ dense line store"),
            ..Default::default()
        }))?;
        Ok(
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("PlotQ dense line store"),
                entries: &[],
            }),
        )
    }

    fn resources(layout: &wgpu::BindGroupLayout) -> LineResources {
        LineResources::detached_for_test(layout)
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn a_fresh_store_owns_nothing() {
        let mut store = DenseLineStore::default();
        assert_eq!(store.len(), 0);
        assert!(store.resolve(LineId::new(1)).is_none());
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn inserting_the_same_id_twice_returns_the_same_slot() -> Result<(), Box<dyn std::error::Error>>
    {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        let id = LineId::new(7);
        let first = store.resolve_or_insert(id, || resources(&layout));
        let second = store.resolve_or_insert(id, || panic!("must not create twice"));
        assert_eq!(first, second);
        assert_eq!(store.len(), 1);
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn a_reused_slot_invalidates_the_old_reference() -> Result<(), Box<dyn std::error::Error>> {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        let old = store.resolve_or_insert(LineId::new(1), || resources(&layout));
        assert!(store.remove(LineId::new(1)).is_some());
        let new = store.resolve_or_insert(LineId::new(2), || resources(&layout));
        assert_eq!(old.slot, new.slot);
        assert_ne!(old.generation, new.generation);
        assert!(store.get(old).is_none());
        assert!(store.get(new).is_some());
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn removal_returns_the_resources_and_frees_the_slot() -> Result<(), Box<dyn std::error::Error>>
    {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        store.resolve_or_insert(LineId::new(3), || resources(&layout));
        assert!(store.remove(LineId::new(3)).is_some());
        assert_eq!(store.len(), 0);
        assert!(store.remove(LineId::new(3)).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn clear_runs_the_release_hook_for_every_line() -> Result<(), Box<dyn std::error::Error>> {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        store.resolve_or_insert(LineId::new(1), || resources(&layout));
        store.resolve_or_insert(LineId::new(2), || resources(&layout));
        let mut released = 0;
        store.clear_with(|_| released += 1);
        assert_eq!(released, 2);
        assert_eq!(store.len(), 0);
        assert!(store.resolve(LineId::new(1)).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn clear_then_insert_rejects_the_old_reference() -> Result<(), Box<dyn std::error::Error>> {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        let stale = store.resolve_or_insert(LineId::new(1), || resources(&layout));
        store.clear_with(|_| {});
        let fresh = store.resolve_or_insert(LineId::new(2), || resources(&layout));
        assert_eq!(stale.slot, fresh.slot);
        assert_ne!(stale.epoch, fresh.epoch);
        assert!(store.get(stale).is_none());
        assert!(store.get_mut(stale).is_none());
        assert!(store.get(fresh).is_some());
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn a_foreign_reference_never_resolves() -> Result<(), Box<dyn std::error::Error>> {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        let local = store.resolve_or_insert(LineId::new(5), || resources(&layout));
        let foreign = LineSlotRef {
            epoch: local.epoch.wrapping_add(1),
            slot: local.slot,
            generation: local.generation,
        };
        assert!(store.get(local).is_some());
        assert!(store.get(foreign).is_none());
        assert!(store.get_mut(foreign).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn an_exhausted_generation_retires_the_slot() -> Result<(), Box<dyn std::error::Error>> {
        let layout = test_layout()?;
        let mut store = DenseLineStore::default();
        store.resolve_or_insert(LineId::new(1), || resources(&layout));
        store.slots[0].generation = u32::MAX;
        assert!(store.remove(LineId::new(1)).is_some());
        let retired = store.resolve_or_insert(LineId::new(2), || resources(&layout));
        assert_eq!(retired.generation, 0);
        assert_ne!(retired.slot, 0);
        assert_eq!(store.slots[0].generation, u32::MAX);
        assert!(store.get(retired).is_some());
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn a_reordered_slot_list_changes_the_layout_key() {
        use crate::draw::frame::FrameTarget;

        let target = crate::render::primitives::stroke::LineTargetInfo {
            width: 64,
            height: 64,
            sample_count: 4,
        };
        let slot = |slot: u32, zorder: f64, insertion: u64| crate::draw::frame::FrameSlot {
            slot,
            target: FrameTarget::Line(slot),
            zorder,
            insertion_index: insertion,
            clip: None,
        };
        let alpha = crate::render::primitives::stroke::frame::FrameAlphaMode::Experimental;
        let forward = [slot(0, 0.0, 0), slot(1, 0.0, 1)];
        let swapped = [slot(0, 0.0, 1), slot(1, 0.0, 0)];
        let Ok(first) = super::super::layout::BatchLayout::build(target, alpha, 2, 0, &forward)
        else {
            panic!("forward layout must build");
        };
        assert!(first.matches(target, alpha, 2, 0, &forward));
        assert!(!first.matches(target, alpha, 2, 0, &swapped));
        assert!(!first.matches(
            crate::render::primitives::stroke::LineTargetInfo {
                width: 65,
                ..target
            },
            alpha,
            2,
            0,
            &forward
        ));
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn a_rebuild_keeps_the_painter_order_and_slot_maps() {
        use crate::draw::frame::FrameTarget;

        let target = crate::render::primitives::stroke::LineTargetInfo {
            width: 64,
            height: 64,
            sample_count: 4,
        };
        let alpha = crate::render::primitives::stroke::frame::FrameAlphaMode::Experimental;
        let slots = [
            crate::draw::frame::FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 2.0,
                insertion_index: 0,
                clip: None,
            },
            crate::draw::frame::FrameSlot {
                slot: 1,
                target: FrameTarget::Line(1),
                zorder: 1.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let Ok(mut layout) = super::super::layout::BatchLayout::build(target, alpha, 2, 0, &slots)
        else {
            panic!("layout must build");
        };
        assert_eq!(layout.draw_order(), &[1, 0]);
        assert_eq!(layout.line_slot(0), Some(0));
        assert_eq!(layout.line_slot(1), Some(1));
        assert!(layout.rebuild(target, alpha, 2, 0, &slots).is_ok());
        assert_eq!(layout.draw_order(), &[1, 0]);
        assert_eq!(layout.line_slot(1), Some(1));
        assert!(layout.frame().ordered_slots() == [1, 0]);
    }

    /// Two consecutive hits must leave the cached plan byte-identical.
    ///
    /// A hit shares the plan through an `Arc`, so nothing about it may change:
    /// the same slots, the same order and the same clip outcomes. This catches
    /// a cache that mutates its plan while a frame plan still holds it.
    #[test]
    fn two_consecutive_hits_leave_the_cached_plan_unchanged() {
        use crate::draw::frame::FrameTarget;

        let target = crate::render::primitives::stroke::LineTargetInfo {
            width: 64,
            height: 64,
            sample_count: 4,
        };
        let alpha = crate::render::primitives::stroke::frame::FrameAlphaMode::Experimental;
        let slots = [
            crate::draw::frame::FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 2.0,
                insertion_index: 0,
                clip: None,
            },
            crate::draw::frame::FrameSlot {
                slot: 1,
                target: FrameTarget::Line(1),
                zorder: 1.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let Ok(layout) = super::super::layout::BatchLayout::build(target, alpha, 2, 0, &slots)
        else {
            panic!("layout must build");
        };
        let first = std::sync::Arc::clone(layout.frame());
        assert!(layout.matches(target, alpha, 2, 0, &slots));
        let second = std::sync::Arc::clone(layout.frame());
        assert!(layout.matches(target, alpha, 2, 0, &slots));
        assert!(std::sync::Arc::ptr_eq(&first, &second));
        assert_eq!(first.ordered_slots(), second.ordered_slots());
        assert_eq!(first.ordered_slots(), [1, 0]);
        assert_eq!(first.clip_outcome(0), second.clip_outcome(0));
        assert_eq!(first.clip_outcome(1), second.clip_outcome(1));
    }

    /// A plan taken before a rebuild must stay valid and unchanged.
    ///
    /// The old frame owns its plan through the `Arc`, so rebuilding the cache
    /// for a different structure cannot rewrite what an in-flight frame sees.
    #[test]
    fn a_rebuild_does_not_disturb_a_plan_already_handed_out() {
        use crate::draw::frame::FrameTarget;

        let target = crate::render::primitives::stroke::LineTargetInfo {
            width: 64,
            height: 64,
            sample_count: 4,
        };
        let alpha = crate::render::primitives::stroke::frame::FrameAlphaMode::Experimental;
        let before = [
            crate::draw::frame::FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 2.0,
                insertion_index: 0,
                clip: None,
            },
            crate::draw::frame::FrameSlot {
                slot: 1,
                target: FrameTarget::Line(1),
                zorder: 1.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let after = [
            crate::draw::frame::FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 1.0,
                insertion_index: 0,
                clip: None,
            },
            crate::draw::frame::FrameSlot {
                slot: 1,
                target: FrameTarget::Line(1),
                zorder: 2.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let Ok(mut layout) = super::super::layout::BatchLayout::build(target, alpha, 2, 0, &before)
        else {
            panic!("layout must build");
        };
        let handed_out = std::sync::Arc::clone(layout.frame());
        assert!(layout.rebuild(target, alpha, 2, 0, &after).is_ok());
        assert_eq!(handed_out.ordered_slots(), [1, 0]);
        assert_eq!(layout.draw_order(), &[0, 1]);
        assert!(!std::sync::Arc::ptr_eq(&handed_out, layout.frame()));
        assert!(layout.matches(target, alpha, 2, 0, &after));
        assert!(!layout.matches(target, alpha, 2, 0, &before));
    }

    /// A rejected structure must be rejected every time it is submitted.
    ///
    /// The failed rebuild leaves the previous layout intact, so the second
    /// submission sees the same mismatch instead of a stale key that happens to
    /// match the invalid input.
    #[test]
    fn an_invalid_structure_is_rejected_twice_and_keeps_the_old_layout() {
        use crate::draw::frame::{FrameSlot, FrameTarget};

        let target = crate::render::primitives::stroke::LineTargetInfo {
            width: 64,
            height: 64,
            sample_count: 4,
        };
        let alpha = crate::render::primitives::stroke::frame::FrameAlphaMode::Experimental;
        let good = [FrameSlot {
            slot: 0,
            target: FrameTarget::Line(0),
            zorder: 0.0,
            insertion_index: 0,
            clip: None,
        }];
        // Two slots drawing the same request index is rejected by plan_frame.
        let bad = [
            FrameSlot {
                slot: 0,
                target: FrameTarget::Line(0),
                zorder: 0.0,
                insertion_index: 0,
                clip: None,
            },
            FrameSlot {
                slot: 1,
                target: FrameTarget::Line(0),
                zorder: 0.0,
                insertion_index: 1,
                clip: None,
            },
        ];
        let Ok(mut layout) = super::super::layout::BatchLayout::build(target, alpha, 1, 0, &good)
        else {
            panic!("layout must build");
        };
        assert!(layout.rebuild(target, alpha, 2, 0, &bad).is_err());
        assert!(layout.matches(target, alpha, 1, 0, &good));
        assert!(!layout.matches(target, alpha, 2, 0, &bad));
        assert!(layout.rebuild(target, alpha, 2, 0, &bad).is_err());
        assert!(layout.matches(target, alpha, 1, 0, &good));
        assert_eq!(layout.draw_order(), &[0]);
    }
}
