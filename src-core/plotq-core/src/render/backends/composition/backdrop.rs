//! Cache one painter-order prefix at native sample precision.
use crate::render::{OffscreenRenderer, RenderError, TARGET_FORMAT};

pub(crate) struct Backdrop {
    pub(super) view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    binding: wgpu::BindGroup,
    pub(super) prefix: usize,
}

impl OffscreenRenderer {
    /// Whether a retained MSAA target exists. The scene owns content invalidation.
    pub fn has_backdrop(&self) -> bool {
        self.backdrop.is_some()
    }

    /// Set the 2D composition mode. None releases storage. A positive count
    /// renders that prefix into the cache. Zero restores a previously submitted
    /// prefix and requires the caller to omit those items from the frame.
    pub fn set_backdrop(&mut self, prefix: Option<usize>) -> Result<(), RenderError> {
        let Some(count) = prefix else {
            self.backdrop = None;
            return Ok(());
        };
        self.retained = None;
        if let Some(layer) = &mut self.backdrop {
            layer.prefix = count;
            return Ok(());
        }
        if count == 0 || self.info.sample_count != 4 {
            return Err(RenderError::Figure(
                "backdrop requires an initial MSAA4 prefix".into(),
            ));
        }
        self.backdrop = Some(Backdrop::new(&self.device, self.width, self.height, count)?);
        Ok(())
    }
}

impl Backdrop {
    pub(super) fn new(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        prefix: usize,
    ) -> Result<Self, RenderError> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("PlotQ retained backdrop"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 4,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let shader = device.create_shader_module(wgpu::include_wgsl!("backdrop.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PlotQ restore backdrop samples"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 4,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(TARGET_FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(RenderError::Figure(error.to_string()));
        }
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ backdrop samples"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        Ok(Self {
            view,
            pipeline,
            binding,
            prefix,
        })
    }

    pub(super) fn restore(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.binding, &[]);
        pass.draw(0..3, 0..1);
    }
}
