//! Device buffers for one scene's marker collections.
//!
//! This module owns the point buffer, the descriptor buffer, the uniform
//! buffer, the bind group that reads them. It
//! distinguishes the bytes a frame *asked* to upload from the bytes a
//! completed submission actually made resident, and ties both to the frame
//! token that produced them, so a late confirmation or abort of an older frame
//! can never touch a newer frame's work.
//!
//! # What a frame may re-upload
//!
//! | change | point bytes | descriptor bytes | uniform bytes |
//! |---|---|---|---|
//! | nothing | 0 | 0 | 0 |
//! | restyle | 0 | 64 per collection | 0 |
//! | resize / reshape | 0 | 64 per collection | 64 per collection |
//! | pan / zoom | 0 | 0 | 64 per collection |
//! | move points | changed range | 0 | 64 per collection |
//!
//! The uniform always follows the transform and the depth, because both are
//! frame facts. The point buffer follows the data revision and the range only.

use super::super::descriptor::{
    CollectionUniform, INSTANCE_STRIDE_BYTES, InstanceDescriptor, UNIFORM_STRIDE_BYTES,
};
use super::super::error::MarkerError;
use super::layout::FrameLayout;
use crate::render::core::memory::upload::FrameUploads;

/// Smallest buffer the renderer allocates, so a one-point collection does not
/// create an 8-byte buffer.
pub const MIN_BUFFER_BYTES: u64 = 4096;

/// Largest storage buffer this device accepts.
pub(crate) fn storage_buffer_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

/// One device buffer and the shadow of its allocation.
pub(crate) struct Buffer {
    label: &'static str,
    usage: wgpu::BufferUsages,
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
    generation: u64,
}

impl Buffer {
    /// Empty buffer slot.
    pub(crate) fn new(label: &'static str, usage: wgpu::BufferUsages) -> Self {
        Self {
            label,
            usage,
            buffer: None,
            capacity: 0,
            generation: 0,
        }
    }

    /// The device buffer, once one has been allocated.
    pub(crate) fn raw(&self) -> Option<&wgpu::Buffer> {
        self.buffer.as_ref()
    }

    /// Bumped on every replacement.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Grow to hold `required` bytes, returning whether a buffer was created.
    ///
    /// A created buffer is empty, so its generation moves and every record
    /// describing the old buffer is invalid.
    ///
    /// # Errors
    ///
    /// [`MarkerError::LimitExceeded`] when `required` exceeds the device limit.
    pub(crate) fn reserve(
        &mut self,
        device: &wgpu::Device,
        required: u64,
        limit: u64,
    ) -> Result<bool, MarkerError> {
        if required == 0 || self.capacity >= required {
            return Ok(false);
        }
        if required > limit {
            return Err(MarkerError::LimitExceeded {
                resource: self.label,
                required,
                limit,
            });
        }
        let capacity = required
            .checked_next_power_of_two()
            .ok_or(MarkerError::LimitExceeded {
                resource: "marker buffer growth",
                required,
                limit,
            })?
            .max(MIN_BUFFER_BYTES)
            .min(limit);
        crate::render::core::diagnostics::counters::record_buffer(capacity);
        self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(self.label),
            size: capacity,
            usage: self.usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        self.capacity = capacity;
        self.generation = self.generation.wrapping_add(1);
        Ok(true)
    }
}

/// The three storage buffers and their bind group.
pub(crate) struct Uploads {
    /// Point buffer: `local` coordinates, 8 bytes per point.
    pub(crate) points: Buffer,
    /// Descriptor buffer: one 64-byte record per collection.
    pub(crate) descriptors: Buffer,
    /// Uniform buffer: one 64-byte transform per collection.
    pub(crate) uniforms: Buffer,
    /// Bind group over the three storage buffers.
    binding: Option<wgpu::BindGroup>,
    /// Buffer generations the current bind group was built from.
    binding_generations: [u64; 3],
}

impl Uploads {
    /// Empty buffers and no bind group.
    pub(crate) fn new() -> Self {
        Self {
            points: Buffer::new("PlotQ marker points", wgpu::BufferUsages::STORAGE),
            descriptors: Buffer::new("PlotQ marker descriptors", wgpu::BufferUsages::STORAGE),
            uniforms: Buffer::new("PlotQ marker uniforms", wgpu::BufferUsages::STORAGE),
            binding: None,
            binding_generations: [0; 3],
        }
    }

    /// Reserve every buffer the layout needs.
    ///
    /// Returns the number of buffers created. A created buffer invalidates
    /// every record describing the previous one, which the caller applies to
    /// its ledger.
    ///
    /// # Errors
    ///
    /// [`MarkerError::LimitExceeded`] when a buffer exceeds the device limit.
    pub(crate) fn reserve(
        &mut self,
        device: &wgpu::Device,
        layout: &FrameLayout,
    ) -> Result<u64, MarkerError> {
        let limit = storage_buffer_limit(device);
        layout.check_limits(limit)?;
        let mut created = 0;
        if self
            .points
            .reserve(device, layout.point_bytes().max(8), limit)?
        {
            created += 1;
        }
        if self
            .descriptors
            .reserve(device, layout.descriptor_bytes(), limit)?
        {
            created += 1;
        }
        if self
            .uniforms
            .reserve(device, layout.uniform_bytes(), limit)?
        {
            created += 1;
        }
        Ok(created)
    }

    /// Stage one collection's points at its layout range.
    ///
    /// `bytes` is the packed `local` coordinate list. Returns the bytes staged.
    pub(crate) fn stage_points(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        layout: &FrameLayout,
        collection: &super::layout::CollectionSlot,
        bytes: &[u8],
    ) -> u64 {
        let Some(buffer) = self.points.raw() else {
            return 0;
        };
        if bytes.is_empty() {
            return 0;
        }
        uploads.write(queue, buffer, layout.point_offset(collection), bytes);
        bytes.len() as u64
    }

    /// Stage one collection's descriptor record.
    pub(crate) fn stage_descriptor(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        layout: &FrameLayout,
        collection: &super::layout::CollectionSlot,
        descriptor: &InstanceDescriptor,
    ) -> u64 {
        let Some(buffer) = self.descriptors.raw() else {
            return 0;
        };
        let bytes = descriptor.to_bytes();
        uploads.write(queue, buffer, layout.descriptor_offset(collection), &bytes);
        INSTANCE_STRIDE_BYTES
    }

    /// Stage optional per-point appearance records in the descriptor buffer.
    pub(crate) fn stage_attributes(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        base: u32,
        bytes: &[u8],
    ) -> u64 {
        if let Some(buffer) = self.descriptors.raw()
            && !bytes.is_empty()
        {
            uploads.write(
                queue,
                buffer,
                u64::from(base) * INSTANCE_STRIDE_BYTES,
                bytes,
            );
            return bytes.len() as u64;
        }
        0
    }

    /// Stage one collection's uniform record.
    pub(crate) fn stage_uniform(
        &mut self,
        queue: &wgpu::Queue,
        uploads: &mut FrameUploads,
        layout: &FrameLayout,
        collection: &super::layout::CollectionSlot,
        uniform: &CollectionUniform,
    ) -> u64 {
        let Some(buffer) = self.uniforms.raw() else {
            return 0;
        };
        let bytes = uniform.to_bytes();
        uploads.write(queue, buffer, layout.uniform_offset(collection), &bytes);
        UNIFORM_STRIDE_BYTES
    }

    /// Bind group over the current buffers, rebuilt when any buffer changed.
    ///
    /// # Errors
    ///
    /// [`MarkerError::Pipeline`] when a storage buffer has not been allocated.
    pub(crate) fn binding(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
    ) -> Result<&wgpu::BindGroup, MarkerError> {
        let generations = [
            self.points.generation(),
            self.descriptors.generation(),
            self.uniforms.generation(),
        ];
        if self.binding.is_none() || self.binding_generations != generations {
            let (Some(points), Some(descriptors), Some(uniforms)) = (
                self.points.raw(),
                self.descriptors.raw(),
                self.uniforms.raw(),
            ) else {
                return Err(MarkerError::Pipeline("marker buffers".into()));
            };
            self.binding = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("PlotQ marker bind group"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: descriptors.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: uniforms.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: points.as_entire_binding(),
                    },
                ],
            }));
            self.binding_generations = generations;
        }
        self.binding
            .as_ref()
            .ok_or(MarkerError::Pipeline("marker bind group".into()))
    }

    /// Current generation of every buffer the bind group reads.
    pub(crate) fn generations(&self) -> [u64; 3] {
        [
            self.points.generation(),
            self.descriptors.generation(),
            self.uniforms.generation(),
        ]
    }

    /// Whether the bind group already reads these generations.
    pub(crate) fn binding_is_current(&self, generations: [u64; 3]) -> bool {
        self.binding.is_some() && self.binding_generations == generations
    }

    /// Bind group currently reading the buffers, without rebuilding it.
    pub(crate) fn binding_group(&self) -> Option<&wgpu::BindGroup> {
        self.binding.as_ref()
    }
}
