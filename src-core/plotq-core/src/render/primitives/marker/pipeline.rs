//! Device-level objects for the marker pipeline: bind group layout and pipeline.
//!
//! The layout is owned here because [`super::resources`] needs it to build bind
//! groups. The legacy factory retains its explicit depth contract; the target
//! factory additionally admits depthless passes and selects shader output for
//! encoded UNORM versus automatic-transfer sRGB attachments.

use super::descriptor::{INSTANCE_STRIDE_BYTES, UNIFORM_STRIDE_BYTES};
use super::error::MarkerError;
use crate::render::core::diagnostics::validation::ValidationScope;

/// Bind group layout for the marker pipeline.
///
/// Binding 0 is the collection descriptor storage buffer, binding 1 the
/// per-collection uniform array, binding 2 the shared point buffer. All are
/// read-only; draw arguments select the collection independently of each point.
pub fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ marker bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_STRIDE_BYTES),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(8),
                },
                count: None,
            },
        ],
    })
}

/// Build the marker pipeline.
///
/// The depth state matches the fill, image and instanced-stroke pipelines so
/// one render pass can mix all of them: `LessEqual` with depth writes, so every
/// marker of one collection shares one plane and the later ones composite over
/// the earlier ones in draw order.
///
/// # Errors
///
/// [`MarkerError::Pipeline`] when WGSL validation or pipeline creation fails.
pub fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<wgpu::RenderPipeline, MarkerError> {
    create_pipeline_inner(
        device,
        layout,
        color_format,
        Some(depth_format),
        sample_count,
        "fs_main",
    )
}

/// Build a marker pipeline for an explicit color/sample/depth target.
///
/// A depthless target uses caller draw order. An sRGB attachment accepts
/// linear premultiplied shader output; a linear UNORM attachment retains the
/// legacy encoded-sRGB output. No target format or sample count is substituted.
///
/// # Errors
///
/// [`MarkerError::Pipeline`] when the requested target or pipeline is invalid.
pub fn create_pipeline_for_target(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    depth_format: Option<wgpu::TextureFormat>,
    sample_count: u32,
) -> Result<wgpu::RenderPipeline, MarkerError> {
    let fragment = if color_format.is_srgb() {
        "fs_linear"
    } else {
        "fs_main"
    };
    create_pipeline_inner(
        device,
        layout,
        color_format,
        depth_format,
        sample_count,
        fragment,
    )
}

fn create_pipeline_inner(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    depth_format: Option<wgpu::TextureFormat>,
    sample_count: u32,
    fragment: &str,
) -> Result<wgpu::RenderPipeline, MarkerError> {
    let error_scope = ValidationScope::new(&device);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ marker WGSL"),
        source: wgpu::ShaderSource::Wgsl(
            format!(
                "{}{}",
                include_str!("marker.wgsl"),
                include_str!("circle.wgsl")
            )
            .into(),
        ),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ marker pipeline layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("PlotQ marker pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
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
        depth_stencil: depth_format.map(|format| wgpu::DepthStencilState {
            format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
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
            entry_point: Some(fragment),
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
        return Err(MarkerError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

#[cfg(test)]
#[path = "pipeline_tests.rs"]
mod tests;
