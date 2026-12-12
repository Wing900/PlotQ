use crate::solve::camera3d::{Camera3d, Camera3dRequest, Projection3d};
use wgpu::util::DeviceExt;

/// Mesh vertex with sRGB color and data-space position.
#[derive(Debug, Clone, Copy)]
pub struct Mesh3dVertex {
    /// Position in data coordinates.
    pub xyz: [f64; 3],
    /// Straight sRGB channels in the range 0 to 1.
    pub rgb: [f32; 3],
}

pub(crate) const ACCUMULATION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub(crate) struct ResidentMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    uniform: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    count: u32,
    origin: [f64; 3],
}

impl ResidentMesh {
    pub(crate) fn pipeline(
        device: &wgpu::Device,
        samples: u32,
        format: wgpu::TextureFormat,
    ) -> Result<wgpu::RenderPipeline, String> {
        Self::build_pipeline(device, samples, format, false)
    }

    pub(crate) fn accumulation_pipeline(
        device: &wgpu::Device,
        samples: u32,
    ) -> Result<wgpu::RenderPipeline, String> {
        Self::build_pipeline(device, samples, ACCUMULATION_FORMAT, true)
    }

    fn build_pipeline(
        device: &wgpu::Device,
        samples: u32,
        format: wgpu::TextureFormat,
        accumulate: bool,
    ) -> Result<wgpu::RenderPipeline, String> {
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let target = wgpu::ColorTargetState {
            format,
            blend: accumulate.then_some(wgpu::BlendState {
                color: add,
                alpha: add,
            }),
            write_mask: wgpu::ColorWrites::ALL,
        };
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ mesh 3D"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("../../core/target/encoded.wgsl"),
                    include_str!("mesh.wgsl")
                )
                .into(),
            ),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(if accumulate {
                "PlotQ transparent mesh 3D"
            } else {
                "PlotQ opaque mesh 3D"
            }),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 24,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                })],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(!accumulate),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if accumulate {
                    "accumulate"
                } else if format.is_srgb() {
                    "fs"
                } else {
                    "fs_encoded"
                }),
                compilation_options: Default::default(),
                targets: &[Some(target)],
            }),
            multiview_mask: None,
            cache: None,
        });
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(e.to_string()),
            None => Ok(pipeline),
        }
    }

    pub(crate) fn new(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        vertices: &[Mesh3dVertex],
        indices: &[u32],
    ) -> Result<Self, String> {
        Self::with_alpha(device, pipeline, vertices, indices, 255)
    }

    pub(crate) fn with_alpha(
        device: &wgpu::Device,
        pipeline: &wgpu::RenderPipeline,
        vertices: &[Mesh3dVertex],
        indices: &[u32],
        alpha: u8,
    ) -> Result<Self, String> {
        let origin = vertices.first().ok_or("empty mesh")?.xyz;
        let limit = device.limits().max_buffer_size;
        if vertices.len() as u64 > limit / 24
            || indices.len() as u64 > limit / 4
            || indices.is_empty()
            || !indices.len().is_multiple_of(3)
            || indices.len() > u32::MAX as usize
            || indices.iter().any(|&i| i as usize >= vertices.len())
        {
            return Err("invalid mesh size or triangle indices".into());
        }
        let mut data = Vec::with_capacity(vertices.len() * 24);
        for vertex in vertices {
            let xyz: [f32; 3] = std::array::from_fn(|i| (vertex.xyz[i] - origin[i]) as f32);
            if !xyz.iter().all(|v| v.is_finite())
                || !vertex.rgb.iter().all(|v| (0.0..=1.0).contains(v))
            {
                return Err("invalid mesh position or color".into());
            }
            let linear = vertex.rgb.map(|c| {
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            });
            data.extend(xyz.into_iter().chain(linear).flat_map(f32::to_le_bytes));
        }
        let upload = |contents, usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let vertices = upload(&data, wgpu::BufferUsages::VERTEX);
        let packed: Vec<_> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let index_buffer = upload(&packed, wgpu::BufferUsages::INDEX);
        // Camera updates only replace the first 80 bytes. Density is immutable
        // until the mesh style changes. WGSL rounds Frame to 16-byte alignment.
        let usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
        let uniform = if alpha == 255 {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 96,
                usage,
                mapped_at_creation: false,
            })
        } else {
            let mut frame = [0_u8; 96];
            let density = -(1.0 - f32::from(alpha) / 255.0).ln();
            frame[80..84].copy_from_slice(&density.to_le_bytes());
            upload(&frame, usage)
        };
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Ok(Self {
            vertices,
            indices: index_buffer,
            uniform,
            bindings,
            count: indices.len() as u32,
            origin,
        })
    }

    pub(crate) fn prepare(
        &self,
        queue: &wgpu::Queue,
        camera: &Camera3d,
        request: Camera3dRequest,
    ) -> Result<(), String> {
        let bytes = self.camera_bytes(camera, request)?;
        queue.write_buffer(&self.uniform, 0, &bytes);
        Ok(())
    }

    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) fn stage_camera(
        &self,
        uploads: &mut crate::render::core::memory::upload::FrameUploads,
        token: crate::render::core::memory::upload::FrameToken,
        camera: &Camera3d,
        request: Camera3dRequest,
    ) -> Result<(), String> {
        let bytes = self.camera_bytes(camera, request)?;
        uploads
            .write_frame(token, &self.uniform, 0, &bytes)
            .map_err(|e| format!("mesh frame upload: {e:?}"))
    }

    fn camera_bytes(
        &self,
        camera: &Camera3d,
        request: Camera3dRequest,
    ) -> Result<[u8; 80], String> {
        let mut m = camera.local_to_clip_matrix();
        let base = camera.data_origin();
        for row in &mut m {
            row[3] += (0..3)
                .map(|i| row[i] * (self.origin[i] - base[i]))
                .sum::<f64>();
        }
        let depth = match request.projection {
            Projection3d::Perspective { focal_length } => {
                // Infinite far plane. Preserve homogeneous clipping across the eye.
                let mut row = m[3];
                row[3] -= request.distance * focal_length * 0.0001;
                row
            }
            Projection3d::Orthographic => {
                // Map the view-direction extent of the data box into (0, 1).
                let half_range = (0..3)
                    .map(|i| (m[2][i] * (request.limits[i][1] - request.limits[i][0])).abs() * 0.5)
                    .sum::<f64>();
                let center = request.limits.map(|[lo, hi]| lo * 0.5 + hi * 0.5);
                let z_center = camera
                    .project_homogeneous(center)
                    .ok_or("invalid mesh box center")?[2];
                let scale = 0.49 * m[3][3] / half_range;
                let mut row = m[2].map(|v| v * scale);
                row[3] = (m[2][3] - z_center) * scale + 0.5 * m[3][3];
                row
            }
        };
        let mut bytes = [0; 80];
        for (i, v) in (0..16).map(|i| m[i % 4][i / 4]).chain(depth).enumerate() {
            let v = v as f32;
            if !v.is_finite() {
                return Err("unrepresentable mesh camera".into());
            }
            bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        Ok(bytes)
    }

    pub(crate) fn draw(&self, pipeline: &wgpu::RenderPipeline, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.count, 0, 0..1);
    }
}
