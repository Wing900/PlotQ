//! Solid buffer allocation, growth and bind groups.
use std::num::NonZeroU64;

use super::{LineError, LineResources, MIN_BUFFER_BYTES, UNIFORM_BYTES};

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
        label: Some("PlotQ line uniform"),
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
        label: Some("PlotQ line bind group"),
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
impl LineResources {
    pub(super) fn ensure_buffers(
        &mut self,
        device: &wgpu::Device,
        point_bytes: u64,
        run_id_bytes: u64,
    ) -> Result<u32, LineError> {
        let limit = storage_buffer_limit(device);
        let point_capacity = grow_bytes(point_bytes, limit)?;
        let run_capacity = grow_bytes(run_id_bytes, limit)?;
        let points = create_storage_buffer(device, "PlotQ line points", point_capacity);
        let run_ids = create_storage_buffer(device, "PlotQ line run ids", run_capacity);
        let uniform = self
            .buffers
            .as_ref()
            .map(|buffers| buffers.uniform.clone())
            .unwrap_or_else(|| create_uniform_buffer(device));
        let bind_group =
            create_bind_group(device, &self.bind_group_layout, &points, &run_ids, &uniform);
        self.buffers = Some(LineBuffers {
            points,
            run_ids,
            uniform,
            bind_group,
            point_capacity_bytes: point_capacity,
            run_id_capacity_bytes: run_capacity,
        });
        self.buffer_epoch = self.buffer_epoch.wrapping_add(1);
        Ok(1)
    }
}
