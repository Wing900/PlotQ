//! Device-level objects for the instanced pipeline: bind group layout and pipeline.
//!
//! The depth route owns the resulting pipeline because it is the only place that
//! knows the depth format and compare function. The bind group layout lives here
//! because [`super::resources`] needs it to build bind groups.

use super::super::LineError;
use super::descriptor::INSTANCE_STRIDE_BYTES;
use crate::render::core::diagnostics::validation::ValidationScope;

/// Bind group layout for the instanced pipeline.
///
/// Binding 0 is the descriptor storage buffer, binding 1 the shared arena point
/// buffer. Both are read-only vertex storage.
pub(crate) fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ instanced line bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(INSTANCE_STRIDE_BYTES),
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
        ],
    })
}

/// Build the instanced segment pipeline.
///
/// The depth attachment state matches the per-artist depth pipelines so one
/// render pass can mix both encodings.
pub(crate) fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
    compare: wgpu::CompareFunction,
    depth_write: bool,
) -> Result<wgpu::RenderPipeline, LineError> {
    let error_scope = ValidationScope::new(&device);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ instanced line WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../instanced.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ instanced line pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("PlotQ instanced line segment pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_segment"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(if color_format.is_srgb() {
                "fs_linear"
            } else {
                "fs_main"
            }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    if let Some(error) = error_scope.finish() {
        return Err(LineError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}
