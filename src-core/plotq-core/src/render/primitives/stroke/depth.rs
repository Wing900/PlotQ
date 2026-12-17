//! Depth-deduplicated transparent pipelines (product candidate).
//!
//! The geometry pipeline is the product `line.wgsl` vertex expansion unchanged.
//! Only the state differs: a `Depth32Float` attachment with `Less` and depth
//! writes, a premultiplied Source-over blend on an `Rgba8Unorm` target, and a
//! fragment module that stores sRGB-encoded premultiplied bytes. The per-artist
//! depth is supplied through the render-pass viewport depth range, so the
//! vertex stages keep `z = 0`, `w = 1` and the same expansion math.

use super::LineError;
use super::dash::pipeline::{DashPipelines, create_depth_render_pipeline};
use super::pipeline::LinePipelines;

/// Depth pipeline state choices used by the experiment's negative cases.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DepthPipelineConfig {
    pub(crate) compare: wgpu::CompareFunction,
    pub(crate) depth_write: bool,
}

/// Pipelines that draw the existing line/curve geometry with depth and encoded
/// premultiplied Source-over blending.
pub(crate) struct DepthStages {
    pub(crate) line: LinePipelines,
    /// Dash variant of the renderer's dash pipelines.
    ///
    /// `None` means the renderer had never prepared a dash request when the
    /// depth route was built, so the frame cannot contain a dash artist. The
    /// depth entry re-checks the plan and reports a typed error if a dash slot
    /// appears without these stages.
    pub(crate) dash: Option<DashPipelines>,
}

/// Create the four solid-stroke depth pipelines against an existing bind-group
/// layout, so resident line and curve bind groups bind unchanged.
///
/// `dash` is the renderer's resident dash pipeline set, when one exists. The
/// dash compute stages and the render bind-group layout are shared, and only
/// the render stage is rebuilt for the depth target, so the resident dash
/// buffers bind to it unchanged.
pub(crate) fn create_depth_stages(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
    bind_group_layout: &wgpu::BindGroupLayout,
    dash: Option<&DashPipelines>,
    config: DepthPipelineConfig,
) -> Result<DepthStages, LineError> {
    let error_scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ depth line vertex WGSL"),
        source: wgpu::ShaderSource::Wgsl(
            concat!(
                include_str!("../../core/target/encoded.wgsl"),
                include_str!("line.wgsl")
            )
            .into(),
        ),
    });
    let fragment = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ depth line fragment WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("depth_fs.wgsl").into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ depth line pipeline layout"),
        bind_group_layouts: &[Some(bind_group_layout)],
        immediate_size: 0,
    });
    let segment = create_pipeline(
        device,
        &vertex,
        &fragment,
        &layout,
        PipelineSpec {
            color_format,
            depth_format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            vertex_entry: "vs_segment",
            label: "PlotQ depth line segment pipeline",
            config,
        },
    );
    let join = create_pipeline(
        device,
        &vertex,
        &fragment,
        &layout,
        PipelineSpec {
            color_format,
            depth_format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            vertex_entry: "vs_join",
            label: "PlotQ depth line join pipeline",
            config,
        },
    );
    let triangles = ["vs_segment", "vs_join"].map(|vertex_entry| {
        create_pipeline(
            device,
            &vertex,
            &fragment,
            &layout,
            PipelineSpec {
                color_format,
                depth_format,
                config,
                sample_count,
                topology: wgpu::PrimitiveTopology::TriangleList,
                vertex_entry,
                label: "PlotQ indexed stroke",
            },
        )
    });
    let disc_cap = create_pipeline(
        device,
        &vertex,
        &fragment,
        &layout,
        PipelineSpec {
            color_format,
            depth_format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleList,
            vertex_entry: "vs_disc_cap",
            label: "PlotQ depth line round cap pipeline",
            config,
        },
    );
    let disc_join = create_pipeline(
        device,
        &vertex,
        &fragment,
        &layout,
        PipelineSpec {
            color_format,
            depth_format,
            sample_count,
            topology: wgpu::PrimitiveTopology::TriangleList,
            vertex_entry: "vs_disc_join",
            label: "PlotQ depth line round join pipeline",
            config,
        },
    );
    if let Some(error) = pollster::block_on(error_scope.pop()) {
        return Err(LineError::Pipeline(error.to_string()));
    }
    let dash = match dash {
        Some(base) => {
            let dash_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("PlotQ dash depth render layout"),
                bind_group_layouts: &[Some(&base.layouts.render)],
                immediate_size: 0,
            });
            let render = create_depth_render_pipeline(
                device,
                &dash_layout,
                color_format,
                depth_format,
                sample_count,
                config.compare,
                config.depth_write,
            )?;
            Some(base.with_depth_render(render))
        }
        None => None,
    };
    Ok(DepthStages {
        line: LinePipelines {
            bind_group_layout: bind_group_layout.clone(),
            segment,
            join,
            triangles,
            disc_cap,
            disc_join,
        },
        dash,
    })
}

struct PipelineSpec<'a> {
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
    topology: wgpu::PrimitiveTopology,
    vertex_entry: &'a str,
    label: &'a str,
    config: DepthPipelineConfig,
}

fn create_pipeline(
    device: &wgpu::Device,
    vertex: &wgpu::ShaderModule,
    fragment: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    spec: PipelineSpec<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: vertex,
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
        depth_stencil: Some(wgpu::DepthStencilState {
            format: spec.depth_format,
            depth_write_enabled: Some(spec.config.depth_write),
            depth_compare: Some(spec.config.compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: spec.sample_count,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: fragment,
            entry_point: Some(if spec.color_format.is_srgb() {
                "fs_linear"
            } else {
                "fs_main"
            }),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: spec.color_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
