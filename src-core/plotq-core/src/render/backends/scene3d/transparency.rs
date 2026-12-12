//! Order-independent mesh transparency. One shared scratch attachment is cleared
//! per 3D run. Resolve into the existing foreground pass before lines and markers.
use super::{ScenePipelines, error};
use crate::render::primitives::mesh3d::{ACCUMULATION_FORMAT, ResidentMesh};
use crate::render::{OffscreenRenderer, RenderError, TARGET_FORMAT};
use std::cell::OnceCell;

pub(super) struct Transparency {
    pub accumulation: wgpu::RenderPipeline,
    resolve: wgpu::RenderPipeline,
    target: OnceCell<Target>,
}

#[derive(Clone)]
pub(super) struct Target {
    pub view: wgpu::TextureView,
    bindings: wgpu::BindGroup,
    resolve: wgpu::RenderPipeline,
}

impl Transparency {
    pub fn get(renderer: &OffscreenRenderer) -> Result<&Self, RenderError> {
        let cache = &ScenePipelines::get(renderer)?.transparency;
        if let Some(existing) = cache.get() {
            return Ok(existing);
        }
        let device = &renderer.device;
        let count = renderer.info.sample_count;
        let accumulation = ResidentMesh::accumulation_pipeline(device, count).map_err(error)?;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ mesh transparency"),
            source: wgpu::ShaderSource::Wgsl(include_str!("transparency.wgsl").into()),
        });
        let resolve = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PlotQ mesh transparency resolve"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if count == 1 { "fs" } else { "fs_msaa" }),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(error(e));
        }
        Ok(cache.get_or_init(|| Self {
            accumulation,
            resolve,
            target: OnceCell::new(),
        }))
    }

    pub fn target(renderer: &OffscreenRenderer) -> Result<Target, RenderError> {
        let pipelines = Self::get(renderer)?;
        if let Some(existing) = pipelines.target.get() {
            return Ok(existing.clone());
        }
        let device = &renderer.device;
        let count = renderer.info.sample_count;
        let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("PlotQ shared mesh optical depth"),
                size: wgpu::Extent3d {
                    width: renderer.width,
                    height: renderer.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: count,
                dimension: wgpu::TextureDimension::D2,
                format: ACCUMULATION_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ mesh transparency samples"),
            layout: &pipelines.resolve.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: u32::from(count > 1),
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let invalid = pollster::block_on(validation.pop());
        let exhausted = pollster::block_on(oom.pop());
        if let Some(e) = exhausted.or(invalid) {
            return Err(error(e));
        }
        Ok(pipelines
            .target
            .get_or_init(|| Target {
                view,
                bindings,
                resolve: pipelines.resolve.clone(),
            })
            .clone())
    }
}

impl ScenePipelines {
    pub(crate) fn release_transparency_target(&mut self) {
        if let Some(pipelines) = self.transparency.get_mut() {
            pipelines.target.take();
        }
    }
}

impl Target {
    pub fn composite(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.resolve);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}
