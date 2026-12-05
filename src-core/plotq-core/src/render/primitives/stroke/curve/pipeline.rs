//! Curve flatten compute layouts and pipelines.
use super::super::LineError;
use crate::render::core::diagnostics::validation::ValidationScope;

/// Compute pipelines for the three flattening passes and the argument pass.
pub(crate) struct CurvePipelines {
    pub(crate) compute_layout: wgpu::BindGroupLayout,
    pub(crate) count: wgpu::ComputePipeline,
    pub(crate) scan: wgpu::ComputePipeline,
    pub(crate) emit: wgpu::ComputePipeline,
    pub(crate) args: wgpu::ComputePipeline,
}

pub(crate) fn create_pipelines(device: &wgpu::Device) -> Result<CurvePipelines, LineError> {
    let error_scope = ValidationScope::new(&device);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("PlotQ curve flatten WGSL"),
        source: wgpu::ShaderSource::Wgsl(include_str!("flatten.wgsl").into()),
    });
    let compute_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("PlotQ curve compute layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            storage_entry(1, false),
            storage_entry(2, true),
            storage_entry(3, true),
            storage_entry(4, true),
            storage_entry(5, true),
            storage_entry(6, true),
            storage_entry(7, true),
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("PlotQ curve compute pipeline layout"),
        bind_group_layouts: &[Some(&compute_layout)],
        immediate_size: 0,
    });
    let build = |label: &'static str, entry: &'static str| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        })
    };
    let count = build("PlotQ curve count", "cs_count");
    let scan = build("PlotQ curve scan", "cs_scan");
    let emit = build("PlotQ curve emit", "cs_emit");
    let args = build("PlotQ curve args", "cs_args");
    if let Some(error) = error_scope.finish() {
        return Err(LineError::Pipeline(error.to_string()));
    }
    Ok(CurvePipelines {
        compute_layout,
        count,
        scan,
        emit,
        args,
    })
}

fn storage_entry(binding: u32, read_write: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage {
                read_only: !read_write,
            },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}
