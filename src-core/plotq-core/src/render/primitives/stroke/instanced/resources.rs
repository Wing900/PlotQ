//! Descriptor storage for the instanced slice: buffer, bind group, generations.
//!
//! This module is the single owner of the descriptor buffer and of the bind
//! group that reads it. It distinguishes the descriptors a frame *asked* to
//! upload from the ones a completed submission actually made resident, and it
//! ties both to the frame token that produced them, so a late confirmation or
//! abort of an older frame can never touch a newer frame's work.

use super::super::LineError;
use super::descriptor::{INSTANCE_STRIDE_BYTES, InstanceDescriptor};
use super::pipeline::create_bind_group_layout;
use crate::render::core::memory::upload::FrameToken;
use crate::render::primitives::stroke::resources::storage_buffer_limit;

mod ledger;
use ledger::DescriptorLedger;

/// Smallest descriptor buffer the renderer allocates.
pub(crate) const MIN_INSTANCE_BUFFER_BYTES: u64 = 4096;

/// Descriptor buffer and bind group owned by the line renderer.
pub(crate) struct InstancedState {
    /// Layout shared by the pipeline and every bind group.
    pub(crate) layout: wgpu::BindGroupLayout,
    /// Descriptor buffer, grown by doubling.
    buffer: Option<wgpu::Buffer>,
    /// Allocated bytes of [`Self::buffer`].
    capacity_bytes: u64,
    /// Bumped on every buffer replacement.
    buffer_generation: u64,
    /// Bind group for the current buffer and arena generation.
    binding: Option<InstancedBinding>,
    /// Device-free, token-bound submitted/pending identities.
    ledger: DescriptorLedger<InstanceDescriptor>,
    /// Reusable byte scratch for the packed descriptor list.
    ///
    /// Packing runs on the CPU once per changed frame, so the buffer keeps its
    /// capacity across frames and a steady-state frame performs no allocation.
    packed: Vec<u8>,
    /// Descriptor bytes written for the most recent frame.
    last_upload_bytes: u64,
}

impl InstancedState {
    /// Empty state with the given layout.
    pub(crate) fn new(layout: wgpu::BindGroupLayout) -> Self {
        Self {
            layout,
            buffer: None,
            capacity_bytes: 0,
            buffer_generation: 0,
            binding: None,
            ledger: DescriptorLedger::default(),
            packed: Vec::new(),
            last_upload_bytes: 0,
        }
    }

    /// Build the state with a freshly created layout.
    pub(crate) fn with_new_layout(device: &wgpu::Device) -> Self {
        Self::new(create_bind_group_layout(device))
    }

    /// Layout the pipeline and every bind group share.
    pub(crate) fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// Whether `descriptors` already match the resident copy.
    ///
    /// A staged but uncommitted list is never resident, because the copy that
    /// would make it so has not been confirmed by a submission yet.
    pub(crate) fn is_resident(&self, descriptors: &[InstanceDescriptor]) -> bool {
        self.ledger.is_resident(descriptors)
    }

    /// Record the descriptors the frame owning `token` will upload.
    ///
    /// The buffer is created or grown here, so the caller can encode the copy
    /// immediately. Nothing becomes resident until [`Self::commit`] with the
    /// same token. Staging a newer frame replaces an older staged list, whose
    /// late commit or abort then finds no record of its own and changes
    /// nothing.
    pub(crate) fn stage(
        &mut self,
        device: &wgpu::Device,
        token: FrameToken,
        descriptors: &[InstanceDescriptor],
    ) -> Result<&wgpu::Buffer, LineError> {
        let needed = (descriptors.len() as u64).saturating_mul(INSTANCE_STRIDE_BYTES);
        let limit = storage_buffer_limit(device);
        if needed == 0 || needed > limit {
            return Err(LineError::LimitExceeded {
                resource: "instance descriptor bytes",
                required: needed,
                limit,
            });
        }
        if self.capacity_bytes < needed {
            let capacity = needed
                .next_power_of_two()
                .max(MIN_INSTANCE_BUFFER_BYTES)
                .min(limit);
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("PlotQ instanced line descriptors"),
                size: capacity,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.capacity_bytes = capacity;
            self.buffer_generation = self.buffer_generation.wrapping_add(1);
            self.binding = None;
            // The new buffer holds no descriptors, so the resident copy is gone.
            self.ledger.invalidate();
        }
        self.ledger.stage(token, descriptors);
        self.buffer.as_ref().ok_or(LineError::InvalidConfiguration {
            name: "instance descriptor buffer",
        })
    }

    /// Pack the staged descriptors into the reused byte scratch.
    ///
    /// Returns the packed bytes, or an empty slice when nothing is staged. The
    /// scratch is cleared first, so a shorter frame never re-sends a longer
    /// frame's tail.
    pub(crate) fn pack_staged(&mut self) -> &[u8] {
        pack_descriptors(&self.ledger.pending, &mut self.packed);
        &self.packed
    }

    /// Start a frame: forget the previous frame's upload size.
    ///
    /// Residency is untouched, so a frame whose descriptors did not change
    /// still writes nothing.
    pub(crate) fn begin_frame(&mut self) {
        self.last_upload_bytes = 0;
    }

    /// Record the bytes this frame wrote into the descriptor buffer.
    pub(crate) fn note_upload_bytes(&mut self, bytes: u64) {
        self.last_upload_bytes = bytes;
    }

    /// Descriptor bytes the most recent frame wrote.
    pub(crate) fn last_upload_bytes(&self) -> u64 {
        self.last_upload_bytes
    }

    /// Mark the staged descriptors resident after a successful submission.
    ///
    /// Only the frame that staged them can confirm them: a token that does not
    /// own the staged list leaves both the staged and the resident copy alone.
    pub(crate) fn commit(&mut self, token: FrameToken) {
        self.ledger.commit(token);
    }

    /// Drop the staged descriptors after a failed or abandoned frame.
    ///
    /// Only the frame that staged them can abort them, so a late abort cannot
    /// discard a newer frame's staged work.
    pub(crate) fn abort(&mut self, token: FrameToken) {
        self.ledger.abort(token);
    }

    /// Bind group currently reading the descriptor and point buffers.
    pub(crate) fn binding_group(&self) -> Option<&wgpu::BindGroup> {
        self.binding.as_ref().map(|binding| &binding.bind_group)
    }

    /// Bind group to use for this frame, rebuilt when either buffer changed.
    pub(crate) fn binding(
        &mut self,
        device: &wgpu::Device,
        points: &wgpu::Buffer,
        arena_generation: u64,
    ) -> Result<(), LineError> {
        let rebuild = match self.binding.as_ref() {
            Some(binding) => {
                binding.buffer_generation != self.buffer_generation
                    || binding.arena_generation != arena_generation
            }
            None => true,
        };
        if rebuild {
            let buffer = self
                .buffer
                .as_ref()
                .ok_or(LineError::InvalidConfiguration {
                    name: "instance descriptor buffer",
                })?;
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("PlotQ instanced line bind group"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: points.as_entire_binding(),
                    },
                ],
            });
            self.binding = Some(InstancedBinding {
                bind_group,
                buffer_generation: self.buffer_generation,
                arena_generation,
            });
        }
        Ok(())
    }
}

/// Pack the real descriptor ABI into caller-owned reusable scratch.
fn pack_descriptors(descriptors: &[InstanceDescriptor], packed: &mut Vec<u8>) {
    packed.clear();
    packed.reserve(descriptors.len() * INSTANCE_STRIDE_BYTES as usize);
    for descriptor in descriptors {
        packed.extend_from_slice(&descriptor.to_bytes());
    }
}

/// Bind group plus the generations it was built from.
pub(crate) struct InstancedBinding {
    /// Group binding the descriptor buffer and the arena point buffer.
    pub(crate) bind_group: wgpu::BindGroup,
    /// Descriptor buffer generation this group reads.
    pub(crate) buffer_generation: u64,
    /// Arena point buffer generation this group reads.
    pub(crate) arena_generation: u64,
}

#[cfg(test)]
mod tests;
