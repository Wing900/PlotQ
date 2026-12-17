use super::LineError;
use super::resources::UNIFORM_BYTES;

/// Outer-owned target metadata for one line frame.
///
/// The outer renderer creates the render pass, the single clear and the MSAA
/// resolve target. The line route only needs the viewport and sample count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineTargetInfo {
    /// Target width in physical pixels.
    pub width: u32,
    /// Target height in physical pixels.
    pub height: u32,
    /// Actual color-attachment sample count.
    pub sample_count: u32,
}

#[derive(Clone)]
pub(crate) struct LinePipelines {
    pub(crate) bind_group_layout: wgpu::BindGroupLayout,
    pub(crate) triangles: [wgpu::RenderPipeline; 2],
    pub(crate) segment: wgpu::RenderPipeline,
    pub(crate) join: wgpu::RenderPipeline,
    pub(crate) disc_cap: wgpu::RenderPipeline,
    pub(crate) disc_join: wgpu::RenderPipeline,
}

pub(crate) fn create_pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Result<LinePipelines, LineError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ line WGSL"),
        source: wgpu::ShaderSource::Wgsl(
            concat!(
                include_str!("../../core/target/encoded.wgsl"),
                include_str!("line.wgsl")
            )
            .into(),
        ),
    });
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ line bind group layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    // The arena binds one shared uniform buffer and selects a
                    // line's 256-byte slot with a dynamic offset. The
                    // independent path passes offset 0.
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(UNIFORM_BYTES),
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
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ line pipeline layout"),
        bind_group_layouts: &[Some(&bind_group_layout)],
        immediate_size: 0,
    });
    let segment = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            vertex_entry: "vs_segment",
            label: "PlotQ line segment pipeline",
        },
    );
    let join = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            vertex_entry: "vs_join",
            label: "PlotQ line join pipeline",
        },
    );
    let triangles = ["vs_segment", "vs_join"].map(|vertex_entry| {
        create_pipeline(
            device,
            &shader,
            &pipeline_layout,
            PipelineSpec {
                format,
                sample_count,
                topology: wgpu::PrimitiveTopology::TriangleList,
                vertex_entry,
                label: "PlotQ indexed stroke",
            },
        )
    });
    let disc_cap = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleList,
            vertex_entry: "vs_disc_cap",
            label: "PlotQ line round cap pipeline",
        },
    );
    let disc_join = create_pipeline(
        device,
        &shader,
        &pipeline_layout,
        PipelineSpec {
            format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleList,
            vertex_entry: "vs_disc_join",
            label: "PlotQ line round join pipeline",
        },
    );
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(LineError::Pipeline(error.to_string()));
    }
    Ok(LinePipelines {
        bind_group_layout,
        segment,
        join,
        triangles,
        disc_cap,
        disc_join,
    })
}

struct PipelineSpec<'a> {
    format: wgpu::TextureFormat,
    sample_count: u32,
    topology: wgpu::PrimitiveTopology,
    vertex_entry: &'a str,
    label: &'a str,
}

fn create_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    spec: PipelineSpec<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(spec.vertex_entry),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: spec.topology,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: spec.sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(if spec.format.is_srgb() {
                "fs_main"
            } else {
                "fs_encoded"
            }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: spec.format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(feature = "experimental-join-filter")]
impl LinePipelines {
    pub(super) fn filtered_triangles(
        &self,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
    ) -> [wgpu::RenderPipeline; 2] {
        let records = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("PlotQ selected triangle records"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PlotQ selected triangles"),
            bind_group_layouts: &[Some(&self.bind_group_layout), Some(&records)],
            immediate_size: 0,
        });
        ["filtered_join", "filtered_segment"].map(|entry| {
            create_pipeline(
                device,
                shader,
                &layout,
                PipelineSpec {
                    format: crate::render::TARGET_FORMAT,
                    sample_count: 4,
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    vertex_entry: entry,
                    label: entry,
                },
            )
        })
    }
}
