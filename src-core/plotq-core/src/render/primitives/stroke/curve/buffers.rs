//! Curve buffers, growth and bind groups.
use super::super::LineError;
use super::super::resources::{
    UNIFORM_BYTES, create_bind_group, create_storage_buffer, grow_bytes,
};
use super::resources::{
    CURVE_ARGS_RECORDS, CURVE_PARAMS_BYTES, CURVE_STATS_BYTES, CurveRebuilt, INDIRECT_RECORD_BYTES,
};

/// Resident buffers for one path.
///
/// `offsets` and `run_ids` are kept so the bind groups keep referring to live
/// handles. Each capacity is tracked separately so that a point-capacity growth
/// never forces a command re-upload.
#[allow(dead_code)]
pub(super) struct CurveBuffers {
    pub(super) commands: wgpu::Buffer,
    pub(super) counts: wgpu::Buffer,
    pub(super) offsets: wgpu::Buffer,
    pub(super) points: wgpu::Buffer,
    pub(super) run_ids: wgpu::Buffer,
    pub(super) caps: wgpu::Buffer,
    pub(super) params: wgpu::Buffer,
    pub(super) stats: wgpu::Buffer,
    pub(super) args: wgpu::Buffer,
    pub(super) uniform: wgpu::Buffer,
    pub(super) compute_group: wgpu::BindGroup,
    pub(super) render_group: wgpu::BindGroup,
    pub(super) cap_group: wgpu::BindGroup,
    pub(super) command_bytes: u64,
    pub(super) count_bytes: u64,
    pub(super) point_bytes: u64,
    pub(super) run_id_bytes: u64,
    pub(super) cap_bytes: u64,
}

// The generated polyline is copyable for explicit diagnostic readback.
pub(super) fn create_point_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    crate::render::core::diagnostics::counters::record_buffer(size);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// Vertex count of the direct round-cap fan drawn for one path.
///
/// The count is CPU-known because cap centres and the arc resolution live in
/// `PreparedCurve`. It travels to the GPU through the parameter block so the
/// args pass can zero the cap record together with the stroke records.
#[allow(clippy::too_many_arguments)]
pub(super) fn ensure_buffers(
    buffers: &mut CurveBuffers,
    device: &wgpu::Device,
    render_layout: &wgpu::BindGroupLayout,
    compute_layout: &wgpu::BindGroupLayout,
    command_bytes: u64,
    count_bytes: u64,
    point_bytes: u64,
    run_id_bytes: u64,
    cap_bytes: u64,
    limit: u64,
) -> Result<CurveRebuilt, LineError> {
    let mut rebuilt = CurveRebuilt::default();
    if buffers.command_bytes < command_bytes {
        let capacity = grow_bytes(command_bytes, limit)?;
        buffers.commands = create_storage_buffer(device, "PlotQ curve commands", capacity);
        buffers.command_bytes = capacity;
        rebuilt.commands = true;
    }
    if buffers.count_bytes < count_bytes {
        let capacity = grow_bytes(count_bytes, limit)?;
        buffers.counts = create_storage_buffer(device, "PlotQ curve counts", capacity);
        buffers.offsets = create_storage_buffer(device, "PlotQ curve offsets", capacity);
        buffers.count_bytes = capacity;
        rebuilt.counts = true;
    }
    if buffers.point_bytes < point_bytes {
        let capacity = grow_bytes(point_bytes, limit)?;
        buffers.points = create_point_buffer(device, "PlotQ curve points", capacity);
        buffers.point_bytes = capacity;
        rebuilt.points = true;
    }
    if buffers.run_id_bytes < run_id_bytes {
        let capacity = grow_bytes(run_id_bytes, limit)?;
        buffers.run_ids = create_storage_buffer(device, "PlotQ curve run ids", capacity);
        buffers.run_id_bytes = capacity;
        rebuilt.points = true;
    }
    if buffers.cap_bytes < cap_bytes {
        let capacity = grow_bytes(cap_bytes, limit)?;
        buffers.caps = create_storage_buffer(device, "PlotQ curve cap points", capacity);
        buffers.cap_bytes = capacity;
        rebuilt.caps = true;
    }
    if rebuilt.any() {
        buffers.compute_group = create_compute_group(
            device,
            compute_layout,
            &buffers.params,
            &buffers.commands,
            &buffers.counts,
            &buffers.offsets,
            &buffers.points,
            &buffers.run_ids,
            &buffers.stats,
            &buffers.args,
        );
        buffers.render_group = create_bind_group(
            device,
            render_layout,
            &buffers.points,
            &buffers.run_ids,
            &buffers.uniform,
        );
        buffers.cap_group = create_bind_group(
            device,
            render_layout,
            &buffers.caps,
            &buffers.run_ids,
            &buffers.uniform,
        );
    }
    Ok(rebuilt)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_buffers(
    device: &wgpu::Device,
    render_layout: &wgpu::BindGroupLayout,
    compute_layout: &wgpu::BindGroupLayout,
    command_bytes: u64,
    count_bytes: u64,
    point_bytes: u64,
    run_id_bytes: u64,
    cap_bytes: u64,
    limit: u64,
) -> Result<CurveBuffers, LineError> {
    let command_bytes = grow_bytes(command_bytes, limit)?;
    let count_bytes = grow_bytes(count_bytes, limit)?;
    let point_bytes = grow_bytes(point_bytes, limit)?;
    let run_id_bytes = grow_bytes(run_id_bytes, limit)?;
    let cap_bytes = grow_bytes(cap_bytes, limit)?;
    let commands = create_storage_buffer(device, "PlotQ curve commands", command_bytes);
    let counts = create_storage_buffer(device, "PlotQ curve counts", count_bytes);
    let offsets = create_storage_buffer(device, "PlotQ curve offsets", count_bytes);
    let points = create_point_buffer(device, "PlotQ curve points", point_bytes);
    let run_ids = create_storage_buffer(device, "PlotQ curve run ids", run_id_bytes);
    let caps = create_storage_buffer(device, "PlotQ curve cap points", cap_bytes);
    let params = create_uniform_buffer_sized(device, "PlotQ curve params", CURVE_PARAMS_BYTES);
    let stats = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PlotQ curve stats"),
        size: CURVE_STATS_BYTES,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_SRC
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let args = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PlotQ curve indirect args"),
        size: CURVE_ARGS_RECORDS * INDIRECT_RECORD_BYTES,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::INDIRECT
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let uniform = create_uniform_buffer_sized(device, "PlotQ curve uniform", UNIFORM_BYTES);
    let compute_group = create_compute_group(
        device,
        compute_layout,
        &params,
        &commands,
        &counts,
        &offsets,
        &points,
        &run_ids,
        &stats,
        &args,
    );
    let render_group = create_bind_group(device, render_layout, &points, &run_ids, &uniform);
    let cap_group = create_bind_group(device, render_layout, &caps, &run_ids, &uniform);
    Ok(CurveBuffers {
        commands,
        counts,
        offsets,
        points,
        run_ids,
        caps,
        params,
        stats,
        args,
        uniform,
        compute_group,
        render_group,
        cap_group,
        command_bytes,
        count_bytes,
        point_bytes,
        run_id_bytes,
        cap_bytes,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_compute_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    params: &wgpu::Buffer,
    commands: &wgpu::Buffer,
    counts: &wgpu::Buffer,
    offsets: &wgpu::Buffer,
    points: &wgpu::Buffer,
    run_ids: &wgpu::Buffer,
    stats: &wgpu::Buffer,
    args: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PlotQ curve compute bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: commands.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: counts.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: offsets.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: points.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: run_ids.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: stats.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: args.as_entire_binding(),
            },
        ],
    })
}

pub(super) fn create_uniform_buffer_sized(
    device: &wgpu::Device,
    label: &str,
    size: u64,
) -> wgpu::Buffer {
    crate::render::core::diagnostics::counters::record_uniform_buffer(size);
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
