//! wgpu pipeline, dynamic uniform ring and bind group for the composite pass.
//!
//! One `CompositeBinding` per scene target. The coverage texture is the same
//! scratch for every artist, so the bind group is created once per coverage
//! allocation and reused; only the dynamic uniform offset changes per layer.
//! `queue.write_buffer` calls before one submit would otherwise overwrite each
//! other, which is why the uniforms live in a strided ring instead of one
//! buffer slot.

use super::CompositeError;
use super::blend::LinearRgba;

/// Bytes of one composite uniform, matching `CompositeUniform` in
/// `composite.wgsl`.
pub const COMPOSITE_UNIFORM_BYTES: u64 = 32;

/// Stride between two uniform slots.
///
/// 256 bytes is the largest supported `minUniformBufferOffsetAlignment` across
/// the current backends, so a fixed stride avoids a device-limit query.
pub const COMPOSITE_UNIFORM_STRIDE: u64 = 256;

/// Largest composite ring the module will allocate.
pub const MAX_COMPOSITE_LAYERS: u32 = 4096;

/// One artist's composite uniform values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositeUniforms {
    /// Linear-light straight colour; alpha is the effective artist alpha.
    pub color: [f32; 4],
    /// Framebuffer-space clip minimum (top-left origin, y down).
    pub clip_min: [f32; 2],
    /// Framebuffer-space clip maximum.
    pub clip_max: [f32; 2],
}

impl CompositeUniforms {
    /// Build the uniform for one layer.
    ///
    /// `clip_framebuffer` is
    /// `ClipRect::framebuffer_bounds` in `render/coverage/clip.rs` for the same
    /// clip the coverage pass uses.
    pub fn new(source: LinearRgba, clip_framebuffer: ([f32; 2], [f32; 2])) -> Self {
        Self {
            color: [source.r, source.g, source.b, source.a],
            clip_min: clip_framebuffer.0,
            clip_max: clip_framebuffer.1,
        }
    }

    /// Packed 32-byte uniform body.
    pub fn to_bytes(&self) -> [u8; COMPOSITE_UNIFORM_BYTES as usize] {
        let mut bytes = [0_u8; COMPOSITE_UNIFORM_BYTES as usize];
        for (index, value) in self
            .color
            .iter()
            .chain(self.clip_min.iter())
            .chain(self.clip_max.iter())
            .enumerate()
        {
            let offset = index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes
    }
}

/// Composite pipeline and the layout its bind groups must use.
pub struct CompositePipelines {
    /// The composite render pipeline.
    pub pipeline: wgpu::RenderPipeline,
    /// Bind group layout matching [`CompositeBinding`].
    pub layout: wgpu::BindGroupLayout,
}

impl CompositePipelines {
    /// Create the composite pipeline for one scene target format.
    ///
    /// `format` is the scene colour format (`Rgba8UnormSrgb` in the current
    /// renderer) and `sample_count` matches the scene attachment, so the
    /// composite blends at the same sample count as the geometry.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, CompositeError> {
        let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GX composite WGSL"),
            source: wgpu::ShaderSource::Wgsl(include_str!("composite.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("GX composite bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(COMPOSITE_UNIFORM_BYTES),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("GX composite pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GX composite pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_composite"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: sample_count,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_composite"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = pollster::block_on(error_scope.pop()) {
            return Err(CompositeError::Pipeline(error.to_string()));
        }
        Ok(Self { pipeline, layout })
    }
}

/// Uniform ring plus the bind group that pairs it with one coverage texture.
pub struct CompositeBinding {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    capacity: u32,
}

impl CompositeBinding {
    /// Create the ring and bind group for one coverage texture.
    ///
    /// `capacity_layers` is the number of artists the ring can describe without
    /// being rebuilt; it is capped by [`MAX_COMPOSITE_LAYERS`].
    pub fn new(
        device: &wgpu::Device,
        pipelines: &CompositePipelines,
        coverage: &wgpu::TextureView,
        capacity_layers: u32,
    ) -> Self {
        let capacity = capacity_layers.clamp(1, MAX_COMPOSITE_LAYERS);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX composite uniform ring"),
            size: u64::from(capacity) * COMPOSITE_UNIFORM_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("GX composite bind group"),
            layout: &pipelines.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(COMPOSITE_UNIFORM_BYTES),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(coverage),
                },
            ],
        });
        Self {
            buffer,
            bind_group,
            capacity,
        }
    }

    /// Layers the ring can describe without a rebuild.
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Whether a plan with `layers` artists needs a larger ring.
    pub const fn needs_growth(&self, layers: u32) -> bool {
        layers > self.capacity
    }

    /// Upload one artist's uniform into slot `slot`.
    pub fn write(
        &self,
        queue: &wgpu::Queue,
        slot: u32,
        uniforms: &CompositeUniforms,
    ) -> Result<(), CompositeError> {
        if slot >= self.capacity {
            return Err(CompositeError::UniformSlot {
                slot,
                capacity: self.capacity,
            });
        }
        let offset = u64::from(slot) * COMPOSITE_UNIFORM_STRIDE;
        queue.write_buffer(&self.buffer, offset, &uniforms.to_bytes());
        Ok(())
    }

    /// Bind the ring at `slot` and draw the fullscreen triangle.
    ///
    /// The caller sets [`CompositePipelines::pipeline`] and begins the pass with
    /// the scene attachment; this call only selects the dynamic offset and the
    /// draw.
    pub fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, slot: u32) {
        let offset = slot * COMPOSITE_UNIFORM_STRIDE as u32;
        pass.set_bind_group(0, &self.bind_group, &[offset]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::blend::LinearRgba;
    use super::{COMPOSITE_UNIFORM_BYTES, COMPOSITE_UNIFORM_STRIDE, CompositeUniforms};

    #[test]
    fn uniform_body_is_thirty_two_bytes_with_wgsl_offsets() {
        let uniforms = CompositeUniforms::new(
            LinearRgba {
                r: 0.25,
                g: 0.5,
                b: 0.75,
                a: 0.5,
            },
            ([1.0, 2.0], [30.0, 40.0]),
        );
        let bytes = uniforms.to_bytes();
        assert_eq!(bytes.len(), COMPOSITE_UNIFORM_BYTES as usize);
        let read = |offset: usize| {
            let mut raw = [0_u8; 4];
            raw.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(raw)
        };
        assert!((read(0) - 0.25).abs() < 1e-6);
        assert!((read(12) - 0.5).abs() < 1e-6);
        assert!((read(16) - 1.0).abs() < 1e-6);
        assert!((read(24) - 30.0).abs() < 1e-6);
    }

    #[test]
    fn dynamic_offset_stride_is_large_enough() {
        const { assert!(COMPOSITE_UNIFORM_STRIDE >= COMPOSITE_UNIFORM_BYTES) };
        assert_eq!(COMPOSITE_UNIFORM_STRIDE % 16, 0);
    }
}
