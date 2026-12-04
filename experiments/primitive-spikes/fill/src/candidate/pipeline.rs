//! Fill pipeline: bind group layout, uniform ABI and the render pipeline.
//!
//! # Uniform ABI
//!
//! One 64-byte block per artist:
//!
//! | offset | field | meaning |
//! |---|---|---|
//! | 0 | `anchor` | `vec2<f32>` display-pixel anchor |
//! | 8 | `viewport` | `vec2<f32>` target size in physical pixels |
//! | 16 | `color` | `vec4<f32>` linear RGB, straight alpha |
//! | 32 | `depth` | `f32` painter depth |
//! | 36 | `pad` | three `u32` to the 64-byte stride |
//!
//! The layout mirrors `struct Uniforms` in `fill.wgsl`; every field is written
//! at its documented offset so the Rust ABI and the shader cannot drift apart
//! silently.
//!
//! # Depth
//!
//! The fill pass shares the ordered route's depth attachment. Its depth is
//! `1 - (rank + 1) / RANK_CAP`, the same formula the stroke depth route uses,
//! so a fill and a line at the same painter rank land on the same depth plane.
//! The compare function is `Less` with depth writes enabled: a later artist at
//! a greater rank writes a smaller depth and wins, and a fill's own triangles
//! cannot double-blend against each other because they share one depth value.

use super::encode::DrawRoute;
use super::request::FillError;

/// Bytes per uniform block.
pub const UNIFORM_STRIDE_BYTES: u64 = 64;

/// Uniform blocks per 256-byte alignment page.
///
/// A bind group's uniform offset must respect the device's
/// `min_uniform_buffer_offset_alignment`, which is 256 bytes on every adapter
/// this spike runs on. Blocks are therefore laid out on 256-byte boundaries
/// rather than packed at their 64-byte size; the wasted bytes are uniform
/// memory, which is cheap, and the alignment is the constraint that actually
/// binds.
pub const UNIFORM_SLOT_BYTES: u64 = 256;

/// Byte offset of one artist's uniform block inside the shared buffer.
pub const fn uniform_offset(slot: u64) -> u64 {
    slot.saturating_mul(UNIFORM_SLOT_BYTES)
}

/// Painter ranks the ordered route admits.
pub const RANK_CAP: u32 = 65_536;

/// Colour format the ordered route's attachments use.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Depth format the ordered route's attachments use.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Sample count of the ordered route's attachments.
pub const SAMPLE_COUNT: u32 = 4;

/// One artist's uniform values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillUniform {
    /// Display-pixel anchor.
    pub anchor: [f32; 2],
    /// Target size in physical pixels.
    pub viewport: [f32; 2],
    /// Linear RGB and straight alpha.
    pub color: [f32; 4],
    /// Painter depth in `[0, 1]`.
    pub depth: f32,
}

impl FillUniform {
    /// Depth for one painter rank, matching the stroke depth route.
    pub fn depth_for(rank: u32) -> f32 {
        1.0 - (rank as f32 + 1.0) / RANK_CAP as f32
    }

    /// Encode the block at its fixed byte offsets.
    pub fn to_bytes(self) -> [u8; UNIFORM_STRIDE_BYTES as usize] {
        let mut bytes = [0_u8; UNIFORM_STRIDE_BYTES as usize];
        put_f32(&mut bytes, 0, self.anchor[0]);
        put_f32(&mut bytes, 4, self.anchor[1]);
        put_f32(&mut bytes, 8, self.viewport[0]);
        put_f32(&mut bytes, 12, self.viewport[1]);
        put_f32(&mut bytes, 16, self.color[0]);
        put_f32(&mut bytes, 20, self.color[1]);
        put_f32(&mut bytes, 24, self.color[2]);
        put_f32(&mut bytes, 28, self.color[3]);
        put_f32(&mut bytes, 32, self.depth);
        bytes
    }
}

fn put_f32(bytes: &mut [u8], offset: usize, value: f32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// Bind group layout: uniform block, points, indices.
pub fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ fill bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_STRIDE_BYTES),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    })
}

/// Build the fill pipeline for one draw route.
///
/// The three routes differ only in the vertex entry point, because that is
/// where the stage decides whether `vertex_index` already names a point
/// (hardware indexed, expanded) or counts invocations into the index list
/// (storage pulling). See `fill.wgsl` for the table.
///
/// # Errors
///
/// [`FillError::Pipeline`] when the device reports a validation error while
/// creating the pipeline.
pub fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    route: DrawRoute,
) -> Result<wgpu::RenderPipeline, FillError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ fill WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("fill.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ fill pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(route.pipeline_label()),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(route.vertex_entry()),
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
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLE_COUNT,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOR_FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(FillError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

#[cfg(test)]
mod tests {
    use super::{FillUniform, RANK_CAP, UNIFORM_STRIDE_BYTES};

    #[test]
    fn uniform_stride_is_64_bytes() {
        assert_eq!(
            core::mem::size_of::<[u8; UNIFORM_STRIDE_BYTES as usize]>(),
            64
        );
    }

    #[test]
    fn uniform_offsets_match_the_documented_layout() {
        let uniform = FillUniform {
            anchor: [1.0, 2.0],
            viewport: [800.0, 600.0],
            color: [0.1, 0.2, 0.3, 0.4],
            depth: 0.5,
        };
        let bytes = uniform.to_bytes();
        let f32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(slot)
        };
        assert_eq!(f32_at(0), 1.0);
        assert_eq!(f32_at(4), 2.0);
        assert_eq!(f32_at(8), 800.0);
        assert_eq!(f32_at(12), 600.0);
        assert_eq!(f32_at(16).to_bits(), 0.1_f32.to_bits());
        assert_eq!(f32_at(28).to_bits(), 0.4_f32.to_bits());
        assert_eq!(f32_at(32), 0.5);
        assert_eq!(f32_at(36), 0.0);
    }

    #[test]
    fn depth_decreases_with_rank() {
        let first = FillUniform::depth_for(0);
        let second = FillUniform::depth_for(1);
        assert!(second < first);
        assert!((FillUniform::depth_for(RANK_CAP - 1)).abs() < 1e-6);
    }
}
