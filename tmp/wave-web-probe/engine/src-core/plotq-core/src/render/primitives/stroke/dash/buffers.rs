//! Dash buffer ownership and bind-group creation.
use super::super::LineError;
use super::resources::MIN_STORAGE_BYTES;

pub(super) struct DashBuffers {
    pub(super) cumdist: wgpu::Buffer,
    pub(super) run_ranges: wgpu::Buffer,
    pub(super) vertices: wgpu::Buffer,
    pub(super) counter: wgpu::Buffer,
    pub(super) args: wgpu::Buffer,
    pub(super) uniform: wgpu::Buffer,
    pub(super) pattern: wgpu::Buffer,
    pub(super) scan_bind_group: wgpu::BindGroup,
    pub(super) tessellate_bind_group: wgpu::BindGroup,
    pub(super) finalize_bind_group: wgpu::BindGroup,
    pub(super) render_bind_group: wgpu::BindGroup,
    pub(super) cumdist_capacity: u64,
    pub(super) run_range_capacity: u64,
    pub(super) vertex_capacity: u64,
    pub(super) run_count: u32,
    pub(super) point_count: u32,
}

pub(super) fn storage_limit(device: &wgpu::Device) -> u64 {
    device
        .limits()
        .max_buffer_size
        .min(device.limits().max_storage_buffer_binding_size)
}

pub(super) fn grow_bytes(required: u64, limit: u64) -> Result<u64, LineError> {
    let required = required.max(4);
    if required > limit {
        return Err(LineError::LimitExceeded {
            resource: "dash storage bytes",
            required,
            limit,
        });
    }
    let target = required
        .next_power_of_two()
        .max(MIN_STORAGE_BYTES)
        .min(limit);
    Ok(target.max(required))
}

pub(super) fn create_storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    crate::render::core::diagnostics::counters::record_buffer(size);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn create_scan_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    points: &wgpu::Buffer,
    run_ranges: &wgpu::Buffer,
    cumdist: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PlotQ dash scan bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: run_ranges.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cumdist.as_entire_binding(),
            },
        ],
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_tessellate_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    points: &wgpu::Buffer,
    run_ranges: &wgpu::Buffer,
    cumdist: &wgpu::Buffer,
    vertices: &wgpu::Buffer,
    counter: &wgpu::Buffer,
    pattern: &wgpu::Buffer,
    run_ids: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PlotQ dash tessellate bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: run_ranges.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: cumdist.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: vertices.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: counter.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: pattern.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: run_ids.as_entire_binding(),
            },
        ],
    })
}

pub(super) fn create_finalize_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    counter: &wgpu::Buffer,
    args: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PlotQ dash finalize bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: counter.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: args.as_entire_binding(),
            },
        ],
    })
}

pub(super) fn create_render_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    vertices: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PlotQ dash render bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: vertices.as_entire_binding(),
            },
        ],
    })
}
