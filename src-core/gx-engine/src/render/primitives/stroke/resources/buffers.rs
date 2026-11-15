//! Solid buffer allocation, growth and bind groups.
use std::num::NonZeroU64;

use super::{LineError, MIN_BUFFER_BYTES, UNIFORM_BYTES};

pub(super) struct LineBuffers {
    pub(super) points: wgpu::Buffer,
    pub(super) run_ids: wgpu::Buffer,
    pub(super) uniform: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) point_capacity_bytes: u64,
    pub(super) run_id_capacity_bytes: u64,
}

pub(crate) fn storage_buffer_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

pub(crate) fn grow_bytes(required: u64, limit: u64) -> Result<u64, LineError> {
    if required == 0 || required > limit {
        return Err(LineError::LimitExceeded {
            resource: "storage buffer bytes",
            required,
            limit,
        });
    }
    let target = required
        .next_power_of_two()
        .max(MIN_BUFFER_BYTES)
        .min(limit);
    Ok(target.max(required))
}

pub(crate) fn create_storage_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    crate::render::core::diagnostics::counters::record_buffer(size);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(crate) fn create_uniform_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    crate::render::core::diagnostics::counters::record_uniform_buffer(UNIFORM_BYTES);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("GX line uniform"),
        size: UNIFORM_BYTES,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(crate) fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    points: &wgpu::Buffer,
    run_ids: &wgpu::Buffer,
    uniform: &wgpu::Buffer,
) -> wgpu::BindGroup {
    crate::render::core::diagnostics::counters::record_bind_group();
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("GX line bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                // Bind exactly one uniform block so a dynamic offset can select
                // any 256-byte slot of a shared buffer. Binding the whole
                // buffer would cap the maximum offset at zero.
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: uniform,
                    offset: 0,
                    size: NonZeroU64::new(UNIFORM_BYTES),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: run_ids.as_entire_binding(),
            },
        ],
    })
}
