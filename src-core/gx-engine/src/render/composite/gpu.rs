//! wgpu pipeline, dynamic uniform ring and bind group for the composite pass.
//!
//! # Storage contract
//!
//! The scene target is `Rgba8Unorm` and holds **encoded** values. The shader
//! writes premultiplied encoded colour and the pipeline blends with
//! `One`/`OneMinusSrcAlpha`, so the arithmetic runs on the stored bytes, the
//! compatible Agg behaviour. An sRGB target is rejected: it would silently
//! decode and re-encode around the blend, changing the colour contract without
//! changing a line of this module.
//!
//! The scene target is also required to be single-sample. Anti-aliasing comes
//! from the coverage attachment, which resolves to one sample per pixel before
//! the composite reads it; a multisampled scene target would add a second,
//! unrelated resolve and make the accumulation lifetime ambiguous.
//!
//! # Uniform slots
//!
//! `queue.write_buffer` calls recorded before one submit are not ordered against
//! each other, so every layer needs its own slot. Slots are **never** reused
//! within a submit and capacity is checked, not clamped: a plan larger than the
//! ring is a typed error. A slot may be reused only after the submission that
//! used it completes.

use super::CompositeError;
use super::blend::Srgba8;
use crate::draw::clip::ScissorRect;

/// Bytes of one composite uniform, matching `CompositeUniform` in
/// `composite.wgsl`.
pub const COMPOSITE_UNIFORM_BYTES: u64 = 48;

/// Stride between two uniform slots.
///
/// The constructor checks this fixed stride against the device's actual
/// dynamic uniform offset alignment before creating the allocation.
pub const COMPOSITE_UNIFORM_STRIDE: u64 = 256;

/// Largest composite ring the module will allocate.
pub const MAX_COMPOSITE_LAYERS: u32 = 4096;

/// Scene colour format this module is written for.
pub const SCENE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const _: () = assert!(COMPOSITE_UNIFORM_STRIDE >= COMPOSITE_UNIFORM_BYTES);
const _: () = assert!(COMPOSITE_UNIFORM_STRIDE.is_multiple_of(16));

/// One artist's composite uniform values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositeUniforms {
    /// Encoded straight colour as `0..=1` floats; `a` is the resolved source
    /// alpha.
    pub color: [f32; 4],
    /// Framebuffer-space clip as `(x, y, right, bottom)`, half-open, pixel
    /// indices. Exactly the resolved scissor.
    pub clip: [u32; 4],
    /// Top-left texel of this artist's tile in the coverage atlas.
    pub tile: [u32; 2],
    /// Padding that keeps the WGSL uniform layout at 48 bytes.
    pub pad: [u32; 2],
}

impl CompositeUniforms {
    /// Build the uniform for one layer.
    ///
    /// `clip` must be the same [`ScissorRect`] the coverage pass used, which is
    /// the clip module's resolved rect for this slot. No second rounding rule
    /// exists here.
    pub fn new(color: Srgba8, alpha: f32, clip: ScissorRect) -> Self {
        Self::new_with_tile(color, alpha, clip, [0, 0])
    }

    /// Build the uniform for one atlas tile.
    ///
    /// `tile` is the tile's top-left texel in the coverage atlas. The clip
    /// stays in scene framebuffer coordinates, so the shader applies the tile
    /// offset only to the texture fetch.
    pub fn new_with_tile(color: Srgba8, alpha: f32, clip: ScissorRect, tile: [u32; 2]) -> Self {
        let mut encoded = color.to_encoded_f32();
        encoded[3] = alpha.clamp(0.0, 1.0);
        Self {
            color: encoded,
            clip: [clip.x(), clip.y(), clip.right(), clip.bottom()],
            tile,
            pad: [0, 0],
        }
    }

    /// Packed 48-byte uniform body: two 16-byte rows plus the tile row.
    pub fn to_bytes(&self) -> [u8; COMPOSITE_UNIFORM_BYTES as usize] {
        let mut bytes = [0_u8; COMPOSITE_UNIFORM_BYTES as usize];
        for (index, value) in self.color.iter().enumerate() {
            let offset = index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (index, value) in self.clip.iter().enumerate() {
            let offset = 16 + index * 4;
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (index, value) in self.tile.iter().enumerate() {
            let offset = 32 + index * 4;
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
    /// Create the composite pipeline for the single-sample encoded scene target.
    ///
    /// # Errors
    ///
    /// [`CompositeError::UnsupportedSceneSamples`] when `sample_count != 1`, and
    /// [`CompositeError::UnsupportedSceneFormat`] for any format other than
    /// [`SCENE_FORMAT`]. Both would change the colour or accumulation contract
    /// silently, so they are rejected instead of adapted.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Result<Self, CompositeError> {
        if sample_count != 1 {
            return Err(CompositeError::UnsupportedSceneSamples {
                requested: sample_count,
            });
        }
        if format != SCENE_FORMAT {
            return Err(CompositeError::UnsupportedSceneFormat {
                format: format_name(format),
            });
        }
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
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_composite"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    // Premultiplied encoded source over premultiplied encoded
                    // destination. With an opaque background the destination is
                    // straight and the two forms coincide.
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

/// Validate and return a ring capacity. Never clamps.
pub fn validate_capacity(requested: u32) -> Result<u32, CompositeError> {
    if requested == 0 || requested > MAX_COMPOSITE_LAYERS {
        return Err(CompositeError::UniformCapacity {
            requested,
            limit: MAX_COMPOSITE_LAYERS,
        });
    }
    Ok(requested)
}

/// Validate one slot against a ring capacity.
pub fn check_slot(slot: u32, capacity: u32) -> Result<u64, CompositeError> {
    if slot >= capacity {
        return Err(CompositeError::UniformSlot { slot, capacity });
    }
    Ok(u64::from(slot) * COMPOSITE_UNIFORM_STRIDE)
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
    /// `capacity_layers` is the number of artists the ring can describe. Zero
    /// and values above [`MAX_COMPOSITE_LAYERS`] are rejected, not clamped.
    pub fn new(
        device: &wgpu::Device,
        pipelines: &CompositePipelines,
        coverage: &wgpu::TextureView,
        capacity_layers: u32,
    ) -> Result<Self, CompositeError> {
        let capacity = validate_capacity(capacity_layers)?;
        check_uniform_alignment(device)?;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX composite uniform ring"),
            size: u64::from(capacity) * COMPOSITE_UNIFORM_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = create_composite_bind_group(device, pipelines, &buffer, coverage);
        Ok(Self {
            buffer,
            bind_group,
            capacity,
        })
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
    ///
    /// The caller assigns a distinct slot per layer in the submit; this call
    /// does not wrap, reuse or overwrite.
    pub fn write(
        &self,
        queue: &wgpu::Queue,
        slot: u32,
        uniforms: &CompositeUniforms,
    ) -> Result<(), CompositeError> {
        let offset = check_slot(slot, self.capacity)?;
        queue.write_buffer(&self.buffer, offset, &uniforms.to_bytes());
        Ok(())
    }

    /// Bind the ring at `slot` and draw the fullscreen triangle.
    ///
    /// The caller sets [`CompositePipelines::pipeline`] and begins the pass with
    /// the scene attachment; this call only selects the dynamic offset and the
    /// draw.
    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        slot: u32,
    ) -> Result<(), CompositeError> {
        let offset = check_slot(slot, self.capacity)?;
        pass.set_bind_group(0, &self.bind_group, &[offset as u32]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

/// Uniform ring shared by every coverage target of one composite pass.
///
/// One aligned upload fills every slot; each draw selects its slot with a
/// dynamic offset. This is the batched counterpart of [`CompositeBinding`],
/// which uploads one slot per call.
pub struct CompositeUniformRing {
    buffer: wgpu::Buffer,
    capacity: u32,
}

impl CompositeUniformRing {
    /// Create the ring for `capacity_layers` artists.
    ///
    /// # Errors
    ///
    /// [`CompositeError::UniformCapacity`] outside `1..=MAX_COMPOSITE_LAYERS`
    /// and [`CompositeError::UniformAlignment`] when the device alignment does
    /// not divide [`COMPOSITE_UNIFORM_STRIDE`].
    pub fn new(device: &wgpu::Device, capacity_layers: u32) -> Result<Self, CompositeError> {
        let capacity = validate_capacity(capacity_layers)?;
        check_uniform_alignment(device)?;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX composite uniform ring (batched)"),
            size: u64::from(capacity) * COMPOSITE_UNIFORM_STRIDE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self { buffer, capacity })
    }

    /// Layers the ring can describe without a rebuild.
    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Upload every slot in one `Queue::write_buffer` call.
    ///
    /// Slots are packed at [`COMPOSITE_UNIFORM_STRIDE`] intervals, which the
    /// constructor verified against the device's dynamic-offset alignment.
    /// Returns the number of slots written.
    pub fn write_all(
        &self,
        queue: &wgpu::Queue,
        uniforms: &[CompositeUniforms],
    ) -> Result<u32, CompositeError> {
        if uniforms.is_empty() {
            return Ok(0);
        }
        if uniforms.len() > self.capacity as usize {
            return Err(CompositeError::UniformSlot {
                slot: uniforms.len() as u32,
                capacity: self.capacity,
            });
        }
        let stride = COMPOSITE_UNIFORM_STRIDE as usize;
        let mut packed = vec![0_u8; uniforms.len() * stride];
        for (index, uniform) in uniforms.iter().enumerate() {
            let offset = index * stride;
            packed[offset..offset + COMPOSITE_UNIFORM_BYTES as usize]
                .copy_from_slice(&uniform.to_bytes());
        }
        queue.write_buffer(&self.buffer, 0, &packed);
        Ok(uniforms.len() as u32)
    }

    /// Bind the ring at `slot` and draw the fullscreen triangle.
    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        bind_group: &'a wgpu::BindGroup,
        slot: u32,
    ) -> Result<(), CompositeError> {
        let offset = check_slot(slot, self.capacity)?;
        pass.set_bind_group(0, bind_group, &[offset as u32]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

/// One uniform ring plus one bind group per coverage target.
///
/// Every bind group references the same ring buffer at offset zero; the draw's
/// dynamic offset selects the layer's slot. Groups are rebuilt when the
/// coverage target set or the ring capacity changes, never per frame.
pub struct CompositeBindings {
    ring: CompositeUniformRing,
    groups: Vec<wgpu::BindGroup>,
}

impl CompositeBindings {
    /// Create the ring and one bind group per coverage view.
    pub fn new(
        device: &wgpu::Device,
        pipelines: &CompositePipelines,
        coverage: &[&wgpu::TextureView],
        capacity_layers: u32,
    ) -> Result<Self, CompositeError> {
        let ring = CompositeUniformRing::new(device, capacity_layers)?;
        let groups = coverage
            .iter()
            .map(|view| create_composite_bind_group(device, pipelines, &ring.buffer, view))
            .collect();
        Ok(Self { ring, groups })
    }

    /// Bind groups currently owned.
    pub fn len(&self) -> usize {
        self.groups.len()
    }

    /// Whether no coverage target is bound.
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Layers the ring can describe without a rebuild.
    pub const fn capacity(&self) -> u32 {
        self.ring.capacity()
    }

    /// Upload every layer uniform in one call.
    pub fn write_all(
        &self,
        queue: &wgpu::Queue,
        uniforms: &[CompositeUniforms],
    ) -> Result<u32, CompositeError> {
        self.ring.write_all(queue, uniforms)
    }

    /// Draw layer `layer_index` with its uniform slot.
    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        layer_index: usize,
        slot: u32,
    ) -> Result<(), CompositeError> {
        let group = self
            .groups
            .get(layer_index)
            .ok_or(CompositeError::UniformSlot {
                slot: layer_index as u32,
                capacity: self.groups.len() as u32,
            })?;
        self.ring.draw(pass, group, slot)
    }
}

fn check_uniform_alignment(device: &wgpu::Device) -> Result<(), CompositeError> {
    let alignment = device.limits().min_uniform_buffer_offset_alignment;
    if alignment == 0 || !COMPOSITE_UNIFORM_STRIDE.is_multiple_of(u64::from(alignment)) {
        return Err(CompositeError::UniformAlignment {
            required: alignment,
            stride: COMPOSITE_UNIFORM_STRIDE,
        });
    }
    Ok(())
}

fn create_composite_bind_group(
    device: &wgpu::Device,
    pipelines: &CompositePipelines,
    buffer: &wgpu::Buffer,
    coverage: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("GX composite bind group"),
        layout: &pipelines.layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(COMPOSITE_UNIFORM_BYTES),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(coverage),
            },
        ],
    })
}

fn format_name(format: wgpu::TextureFormat) -> &'static str {
    match format {
        wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
        wgpu::TextureFormat::Rgba8UnormSrgb => "rgba8unorm-srgb",
        wgpu::TextureFormat::Bgra8Unorm => "bgra8unorm",
        wgpu::TextureFormat::Bgra8UnormSrgb => "bgra8unorm-srgb",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::super::CompositeError;
    use super::super::blend::Srgba8;
    use super::{
        COMPOSITE_UNIFORM_BYTES, COMPOSITE_UNIFORM_STRIDE, CompositeUniforms, MAX_COMPOSITE_LAYERS,
        check_slot, validate_capacity,
    };
    use crate::draw::clip::ScissorRect;

    #[test]
    fn uniform_body_is_forty_eight_bytes_with_wgsl_offsets() {
        let clip = match ScissorRect::new(3, 5, 10, 20) {
            Ok(rect) => rect,
            Err(error) => panic!("{error}"),
        };
        let color = Srgba8 {
            r: 255,
            g: 128,
            b: 0,
            a: 200,
        };
        let uniforms = CompositeUniforms::new_with_tile(color, 0.5, clip, [0, 480]);
        assert_eq!(uniforms.color[0], 1.0);
        assert_eq!(uniforms.color[1], 128.0 / 255.0);
        assert_eq!(uniforms.color[3], 0.5);
        assert_eq!(uniforms.clip, [3, 5, 13, 25]);
        let bytes = uniforms.to_bytes();
        assert_eq!(bytes.len(), COMPOSITE_UNIFORM_BYTES as usize);
        let read = |offset: usize| {
            let mut raw = [0_u8; 4];
            raw.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(raw)
        };
        assert_eq!(read(16), 3);
        assert_eq!(read(20), 5);
        assert_eq!(read(24), 13);
        assert_eq!(read(28), 25);
        assert_eq!(read(32), 0);
        assert_eq!(read(36), 480);
    }

    #[test]
    fn slots_are_checked_not_wrapped() {
        assert_eq!(check_slot(0, 4).ok(), Some(0));
        assert_eq!(check_slot(3, 4).ok(), Some(3 * COMPOSITE_UNIFORM_STRIDE));
        assert!(matches!(
            check_slot(4, 4),
            Err(CompositeError::UniformSlot {
                slot: 4,
                capacity: 4
            })
        ));
    }

    #[test]
    fn capacity_is_rejected_outside_the_supported_range() {
        assert!(validate_capacity(0).is_err());
        assert_eq!(
            validate_capacity(MAX_COMPOSITE_LAYERS).ok(),
            Some(MAX_COMPOSITE_LAYERS)
        );
        assert!(validate_capacity(MAX_COMPOSITE_LAYERS + 1).is_err());
    }

    #[test]
    fn stride_satisfies_alignment_and_body_size() {
        const {
            assert!(COMPOSITE_UNIFORM_STRIDE >= COMPOSITE_UNIFORM_BYTES);
            assert!(COMPOSITE_UNIFORM_STRIDE.is_multiple_of(16));
        }
    }
}
