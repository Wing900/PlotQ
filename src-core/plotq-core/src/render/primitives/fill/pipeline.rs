//! One pipeline and one shared binding layout for every fill in a scene.
use super::FillError;
use crate::render::core::diagnostics::validation::ValidationScope;
use crate::render::core::target::{COLOR_FORMAT, SAMPLE_COUNT};

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod target_tests;

pub(super) struct Pipeline {
    pub layout: wgpu::BindGroupLayout,
    pub render: wgpu::RenderPipeline,
}
impl Pipeline {
    pub fn new(device: &wgpu::Device) -> Result<Self, FillError> {
        // Legacy COLOR_FORMAT is Rgba8Unorm, selecting encoded fs_main.
        Self::new_for_target(
            device,
            COLOR_FORMAT,
            Some(wgpu::TextureFormat::Depth32Float),
            SAMPLE_COUNT,
        )
    }

    /// Match the caller's attachments; no depth means actual pass painter order.
    pub fn new_for_target(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth: Option<wgpu::TextureFormat>,
        sample_count: u32,
    ) -> Result<Self, FillError> {
        let fragment = if format.is_srgb() {
            "fs_linear"
        } else {
            "fs_main"
        };
        Self::build(device, format, depth, sample_count, fragment)
    }

    fn build(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth: Option<wgpu::TextureFormat>,
        sample_count: u32,
        fragment: &str,
    ) -> Result<Self, FillError> {
        let scope = ValidationScope::new(&device);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("PlotQ fill shared table layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(48),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ fill shared mesh"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fill.wgsl").into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PlotQ fill pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attrs = wgpu::vertex_attr_array![0=>Float32x2,1=>Uint32];
        let render = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PlotQ ordered resident fill"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attrs,
                })],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: depth.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: sample_count,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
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
        if let Some(error) = scope.finish() {
            return Err(FillError::Pipeline(error.to_string()));
        }
        Ok(Self { layout, render })
    }
}
