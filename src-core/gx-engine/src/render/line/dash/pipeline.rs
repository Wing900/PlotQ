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

/// Create the dash shader module and pipelines for one target format.
pub(crate) fn create_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<DashPipelines, LineError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("GX dash compute WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("dash.wgsl").into()),
    });
    let render_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("GX dash render WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("dash_render.wgsl").into()),
    });

    let scan_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("GX dash scan layout"),
        entries: &[
            uniform_entry(0),
            storage_entry(1, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(2, true, wgpu::ShaderStages::COMPUTE),
            storage_entry(3, false, wgpu::ShaderStages::COMPUTE),
        ],
    });
    let tessellate_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("GX dash tessellate layout"),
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
        label: Some("GX dash finalize layout"),
        entries: &[
            uniform_entry(0),
            storage_entry(5, false, wgpu::ShaderStages::COMPUTE),
            storage_entry(7, false, wgpu::ShaderStages::COMPUTE),
        ],
    });
    let render_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("GX dash render layout"),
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
        label: Some("GX dash compute layout"),
        bind_group_layouts: &[Some(&scan_layout)],
        immediate_size: 0,
    });
    let tessellate_pipeline_layout =
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("GX dash tessellate layout"),
            bind_group_layouts: &[Some(&tessellate_layout)],
            immediate_size: 0,
        });
    let finalize_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("GX dash finalize layout"),
        bind_group_layouts: &[Some(&finalize_layout)],
        immediate_size: 0,
    });
    let render_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("GX dash render layout"),
        bind_group_layouts: &[Some(&render_layout)],
        immediate_size: 0,
    });

    let scan = create_compute_pipeline(
        device,
        &scan_pipeline_layout,
        &shader,
        "cs_scan",
        "GX dash scan",
    );
    let tessellate = create_compute_pipeline(
        device,
        &tessellate_pipeline_layout,
        &shader,
        "cs_tessellate",
        "GX dash tessellate",
    );
    let finalize = create_compute_pipeline(
        device,
        &finalize_pipeline_layout,
        &shader,
        "cs_finalize",
        "GX dash finalize",
    );
    let render = create_render_pipeline(
        device,
        &render_pipeline_layout,
        &render_shader,
        format,
        sample_count,
    );

    if let Some(error) = pollster::block_on(error_scope.pop()) {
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

fn create_render_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("GX dash render pipeline"),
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
            entry_point: Some("fs_dash"),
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
