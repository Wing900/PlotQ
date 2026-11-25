//! Resident segment projection. The output is an intermediate storage ABI,
//! pending integration with Stroke's point/run and cap/join contracts.

use crate::solve::camera3d::Camera3d;
use wgpu::util::DeviceExt;

const WORKGROUP: u32 = 64;
/// Output stride: endpoint xy pairs, flags at byte 16, then padding.
pub const EDGE_BYTES: u64 = 32;
/// Bit 0 is visible; bits 1 and 2 retain original endpoints A and B.
pub const EDGE_VISIBLE: u32 = 1;

/// Projection construction or camera validation failure.
#[derive(Debug, PartialEq, Eq)]
pub enum ProjectionError {
    /// Fewer than two points or the buffers/dispatch exceed device limits.
    Capacity,
    /// A finite local point or camera coefficient cannot be encoded.
    Precision,
    /// The w guard must be positive, normal and finite in f32.
    InvalidGuard,
    /// Shader or pipeline validation failed.
    Pipeline(String),
}

/// Shared compute pipeline; reuse across resident lines on the same device.
pub struct ProjectionPipeline(wgpu::ComputePipeline);

impl ProjectionPipeline {
    /// Compile and validate the projection pipeline.
    pub fn new(device: &wgpu::Device) -> Result<Self, ProjectionError> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GX 3D segments"),
            source: wgpu::ShaderSource::Wgsl(include_str!("segments.wgsl").into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("GX resident segment projection"),
            layout: None,
            module: &shader,
            entry_point: Some("project"),
            compilation_options: Default::default(),
            cache: None,
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(ProjectionError::Pipeline(error.to_string()));
        }
        Ok(Self(pipeline))
    }
}

/// Fixed-anchor point storage and one projected edge slot per source edge.
pub struct ResidentSegments {
    anchor: [f64; 3],
    edge_count: u32,
    uniform: wgpu::Buffer,
    output: wgpu::Buffer,
    bindings: wgpu::BindGroup,
}

impl ResidentSegments {
    /// Encode finite points once; any non-finite point represents a break.
    pub fn new(
        device: &wgpu::Device,
        pipeline: &ProjectionPipeline,
        points: &[[f64; 3]],
    ) -> Result<Self, ProjectionError> {
        let count = u32::try_from(points.len()).map_err(|_| ProjectionError::Capacity)?;
        let limits = device.limits();
        let cap = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size.into());
        if count < 2
            || u64::from(count) * 16 > cap
            || u64::from(count - 1) * EDGE_BYTES > cap
            || (count - 1).div_ceil(WORKGROUP) > limits.max_compute_workgroups_per_dimension
        {
            return Err(ProjectionError::Capacity);
        }
        let finite = |p: &[f64; 3]| p.iter().all(|x| x.is_finite());
        let anchor = points.iter().copied().find(finite).unwrap_or([0.; 3]);
        let mut bytes = Vec::with_capacity(count as usize * 16);
        for point in points {
            if finite(point) {
                for i in 0..3 {
                    bytes.extend_from_slice(&narrow(point[i] - anchor[i])?.to_le_bytes());
                }
                bytes.extend_from_slice(&1.0f32.to_le_bytes());
            } else {
                bytes.extend_from_slice(&[0; 16]);
            }
        }
        let source = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("GX 3D anchored positions"),
            contents: &bytes,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX 3D camera uniform"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let output = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX 3D projected edges"),
            size: u64::from(count - 1) * EDGE_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("GX 3D projection bindings"),
            layout: &pipeline.0.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: source.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        Ok(Self {
            anchor,
            edge_count: count - 1,
            uniform,
            output,
            bindings,
        })
    }

    /// Update only the 80-byte camera uniform. Submit all work for this camera
    /// before writing another camera for this resident line.
    pub fn write_camera(
        &self,
        queue: &wgpu::Queue,
        camera: &Camera3d,
        min_w: f32,
    ) -> Result<(), ProjectionError> {
        if !min_w.is_normal() || min_w <= 0.0 {
            return Err(ProjectionError::InvalidGuard);
        }
        let delta = std::array::from_fn::<_, 3, _>(|i| self.anchor[i] - camera.data_origin()[i]);
        let mut matrix = camera.local_to_clip_matrix();
        for row in &mut matrix {
            row[3] += (0..3).map(|i| row[i] * delta[i]).sum::<f64>();
        }
        let mut bytes = [0; 80];
        for col in 0..4 {
            for (row, values) in matrix.iter().enumerate() {
                let offset = (4 * col + row) * 4;
                bytes[offset..offset + 4].copy_from_slice(&narrow(values[col])?.to_le_bytes());
            }
        }
        bytes[64..68].copy_from_slice(&min_w.to_le_bytes());
        bytes[68..72].copy_from_slice(&self.edge_count.to_le_bytes());
        queue.write_buffer(&self.uniform, 0, &bytes);
        Ok(())
    }

    /// Encode projection after a successful camera write. Use the pipeline
    /// that created these bindings. This method does not submit or read back.
    pub fn encode(&self, pipeline: &ProjectionPipeline, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("GX 3D segments"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&pipeline.0);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.dispatch_workgroups(self.edge_count.div_ceil(WORKGROUP), 1, 1);
    }

    /// Requested source, output and camera buffer bytes; excludes driver overhead.
    pub fn buffer_bytes(&self) -> u64 {
        (u64::from(self.edge_count) + 1) * 16 + self.output.size() + self.uniform.size()
    }

    /// GPU-resident edge slots in source order. Invisible slots are zero.
    pub fn output(&self) -> &wgpu::Buffer {
        &self.output
    }
}

fn narrow(value: f64) -> Result<f32, ProjectionError> {
    let narrowed = value as f32;
    narrowed
        .is_finite()
        .then_some(narrowed)
        .ok_or(ProjectionError::Precision)
}
