//! Dash compute/render pipelines and binding layouts.
use super::super::LineError;

/// Shared dash bind-group layouts. Created once on the first dash request.
#[derive(Clone)]
pub(crate) struct DashLayouts {
    pub(crate) scan: wgpu::BindGroupLayout,
    pub(crate) tessellate: wgpu::BindGroupLayout,
    pub(crate) finalize: wgpu::BindGroupLayout,
    pub(crate) render: wgpu::BindGroupLayout,
}

/// Dash compute/render pipelines. The solid path never creates these.
pub(crate) struct DashPipelines {
    pub(crate) layouts: DashLayouts,
    pub(crate) scan: wgpu::ComputePipeline,
    pub(crate) tessellate: wgpu::ComputePipeline,
    pub(crate) finalize: wgpu::ComputePipeline,
    pub(crate) render: wgpu::RenderPipeline,
}

#[cfg(feature = "experimental-depth")]
impl DashPipelines {
    /// Copy every handle but replace the render stage with a depth variant.
    ///
    /// Compute pipelines and bind-group layouts carry no target format, so the
    /// depth route shares them with the renderer's own dash state. Only
    /// [`Self::render`] differs, and the resident dash buffers bind to it
    /// unchanged because the render bind-group layout is the same.
    pub(crate) fn with_depth_render(&self, render: wgpu::RenderPipeline) -> Self {
        Self {
            layouts: self.layouts.clone(),
            scan: self.scan.clone(),
            tessellate: self.tessellate.clone(),
            finalize: self.finalize.clone(),
            render,
        }
    }
}

/// Create the dash shader module and pipelines for one target format.
pub(crate) fn create_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<DashPipelines, LineError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ dash compute WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("dash.wgsl").into()),
    });
    let render_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ dash render WGSL"),
        source: wgpu::ShaderSource::Wgsl(
            concat!(
                include_str!("../../../core/target/encoded.wgsl"),
                include_str!("dash_render.wgsl")
            )
            .into(),
        ),
    });

    let scan_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ dash scan layout"),
        entries: &[
            uniform_entry(0),
            storage_entry(1, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(2, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(3, false, wgpu::ShaderStages::COMPUTE),
        ],
    });
    let tessellate_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ dash tessellate layout"),
        entries: &[
            uniform_entry(0),
            storage_entry(1, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(2, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(3, false, wgpu::ShaderStages::COMPUTE),
            storage_entry(4, false, wgpu::ShaderStages::COMPUTE),
            storage_entry(5, false, wgpu::ShaderStages::COMPUTE),
            storage_entry(6, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(8, true, wgpu::ShaderStages::COMPUTE),
        ],
    });
    let finalize_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ dash finalize layout"),
        entries: &[
            uniform_entry(0),
            storage_entry(5, false, wgpu::ShaderStages::COMPUTE),
            storage_entry(7, false, wgpu::ShaderStages::COMPUTE),
        ],
    });
    let render_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ dash render layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            storage_entry(1, true, wgpu::ShaderStages::VERTEX),
        ],
    });

    let scan_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ dash compute layout"),
        bind_group_layouts: &[Some(&scan_layout)],
        immediate_size: 0,
    });
    let tessellate_pipeline_layout =
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PlotQ dash tessellate layout"),
            bind_group_layouts: &[Some(&tessellate_layout)],
            immediate_size: 0,
        });
    let finalize_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ dash finalize layout"),
        bind_group_layouts: &[Some(&finalize_layout)],
        immediate_size: 0,
    });
    let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ dash render layout"),
        bind_group_layouts: &[Some(&render_layout)],
        immediate_size: 0,
    });

    let scan = create_compute_pipeline(
        device,
        &scan_pipeline_layout,
        &shader,
        "cs_scan",
        "PlotQ dash scan",
    );
    let tessellate = create_compute_pipeline(
        device,
        &tessellate_pipeline_layout,
        &shader,
        "cs_tessellate",
        "PlotQ dash tessellate",
    );
    let finalize = create_compute_pipeline(
        device,
        &finalize_pipeline_layout,
        &shader,
        "cs_finalize",
        "PlotQ dash finalize",
    );
    let render = create_render_pipeline(
        device,
        &render_pipeline_layout,
        &render_shader,
        format,
        sample_count,
    );

    if let Some(error) = crate::render::core::validation::finish(device, error_scope) {
        return Err(LineError::Pipeline(error.to_string()));
    }
    Ok(DashPipelines {
        layouts: DashLayouts {
            scan: scan_layout,
            tessellate: tessellate_layout,
            finalize: finalize_layout,
            render: render_layout,
        },
        scan,
        tessellate,
        finalize,
        render,
    })
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_entry(
    binding: u32,
    read_only: bool,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn create_compute_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    label: &str,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        module: shader,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// Create the dash render pipeline for the ordered MSAA depth route.
///
/// The compute pipelines are format-independent and stay resident in
/// [`DashPipelines`]; only this render stage differs, because the depth route
/// draws into an `Rgba8Unorm` target with a `Depth32Float` attachment and a
/// premultiplied Source-over blend. The vertex stage is the same screen-space
/// expansion, so the tessellated vertices are consumed unchanged and the
/// per-artist depth arrives through the viewport depth range.
#[cfg(feature = "experimental-depth")]
pub(crate) fn create_depth_render_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
    compare: wgpu::CompareFunction,
    depth_write: bool,
) -> Result<wgpu::RenderPipeline, LineError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ dash depth render WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("depth_render.wgsl").into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("PlotQ dash depth render pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_dash"),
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
                "fs_dash_linear"
            } else {
                "fs_dash"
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
    if let Some(error) = crate::render::core::validation::finish(device, error_scope) {
        return Err(LineError::Pipeline(error.to_string()));
    }
    Ok(pipeline)
}

fn create_render_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("PlotQ dash render pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_dash"),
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
            module: shader,
            entry_point: Some(if format.is_srgb() {
                "fs_dash"
            } else {
                "fs_dash_encoded"
            }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
