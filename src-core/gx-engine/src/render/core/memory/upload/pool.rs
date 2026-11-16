//! Reusable mapped staging-slot pool and copy encoding.

use super::*;

impl FrameUploads {
    #[cfg(test)]
    pub(super) fn total_capacity(&self) -> u64 {
        self.slots.iter().map(|slot| slot.capacity).sum()
    }

    pub(super) fn drain(&mut self) {
        while let Ok((id, generation, mapped)) = self.recycled.try_recv() {
            let Some(slot) = self
                .slots
                .iter_mut()
                .find(|slot| slot.id == id && slot.generation == generation)
            else {
                continue;
            };
            if slot.state == SlotState::Free {
                // A free slot has no outstanding hand-off. Ignoring a
                // duplicate return keeps its mapped flag truthful.
                continue;
            }
            slot.mapped = mapped;
            slot.state = match (slot.state, mapped) {
                (SlotState::Submitted | SlotState::Lost, true) => SlotState::Free,
                (SlotState::Submitted, false) => SlotState::Lost,
                (state, _) => state,
            };
        }
    }

    /// Find or create a slot for `used` bytes.
    ///
    /// Slot records stay within `MAX_SLOTS` and the pool stays within
    /// `MAX_TOTAL_BYTES`. Both budgets count lost slots. When only submitted
    /// slots remain, the caller falls back to native writes instead of waiting.
    pub(super) fn acquire(&mut self, used: u64) -> Option<u64> {
        self.drain();
        if used > MAX_SLOT_BYTES {
            return None;
        }
        if let Some(slot) = self
            .slots
            .iter()
            .find(|slot| slot.state == SlotState::Free && slot.capacity >= used)
        {
            return Some(slot.id);
        }
        let capacity = used
            .max(COPY_ALIGN)
            .next_power_of_two()
            .clamp(MIN_SLOT_BYTES, MAX_SLOT_BYTES);
        loop {
            let metas: Vec<SlotMeta> = self
                .slots
                .iter()
                .map(|slot| SlotMeta {
                    id: slot.id,
                    capacity: slot.capacity,
                    state: slot.state,
                })
                .collect();
            match make_room(&metas, capacity) {
                Room::Ready => break,
                Room::Evict(index) => self.evict(index),
                Room::Full => return None,
            }
        }
        let device = self.device.as_ref()?;
        let id = self.next_slot;
        self.next_slot = self.next_slot.wrapping_add(1);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX frame upload staging"),
            size: capacity,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        self.slots.push(Slot {
            id,
            generation: 0,
            buffer,
            capacity,
            state: SlotState::Free,
            mapped: true,
        });
        Some(id)
    }

    fn evict(&mut self, index: usize) {
        let slot = self.slots.swap_remove(index);
        if slot.mapped {
            slot.buffer.unmap();
        }
        #[cfg(test)]
        {
            self.stats.evictions += 1;
        }
        // Only this module's reference is released. A submission that already
        // reads the buffer keeps it alive until its fence completes, and its
        // late callback is ignored because the id is gone.
        drop(slot);
    }

    /// Write the arena into a free slot and encode the copies. Returns false
    /// when the slot is not in the mapped state we expect, so the caller can
    /// fall back to native writes instead of dropping the upload.
    pub(super) fn encode_slot(
        &mut self,
        id: u64,
        used: u64,
        encoder: &mut wgpu::CommandEncoder,
    ) -> bool {
        let Some(index) = self.slots.iter().position(|slot| slot.id == id) else {
            return false;
        };
        let (buffer, capacity, generation) = {
            let slot = &self.slots[index];
            (
                slot.buffer.clone(),
                slot.capacity,
                slot.generation.wrapping_add(1),
            )
        };
        if capacity < used {
            return false;
        }
        let Ok(mut view) = buffer.slice(..).get_mapped_range_mut() else {
            let slot = &mut self.slots[index];
            slot.mapped = false;
            slot.state = SlotState::Lost;
            return false;
        };
        view.slice(0..self.arena.len()).copy_from_slice(&self.arena);
        drop(view);
        buffer.unmap();
        {
            let slot = &mut self.slots[index];
            slot.mapped = false;
            slot.generation = generation;
        }
        for span in &self.spans {
            let Some(target) = span.target.as_ref() else {
                continue;
            };
            if span.dropped {
                continue;
            }
            encoder.copy_buffer_to_buffer(
                &buffer,
                span.start as u64,
                target,
                span.offset,
                span.len as u64,
            );
            self.copies += 1;
        }
        let sender = self.returned.clone();
        encoder.map_buffer_on_submit(&buffer, wgpu::MapMode::Write, .., move |result| {
            let _ = sender.send((id, generation, result.is_ok()));
        });
        self.slots[index].state = SlotState::Submitted;
        true
    }
}

impl Drop for FrameUploads {
    fn drop(&mut self) {
        // A mapped buffer must not outlive the device that owns it. Unmapping
        // an already unmapped buffer is a validation error, so the state is
        // tracked with the slot.
        for slot in &self.slots {
            if slot.mapped {
                slot.buffer.unmap();
            }
        }
    }
}
