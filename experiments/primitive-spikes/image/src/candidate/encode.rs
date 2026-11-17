//! Encode stage: borrow the pass, bind resources, draw one quad.
//!
//! The candidate never owns a pass, encoder or submit; the driving frame
//! hands it a `RenderPass` and the candidate adds exactly one draw call.
//! Painter order stays the driver's decision.

use super::prepare::ImagePreparer;
use super::resources::Generation;

/// Summary of one encode call.
#[derive(Debug, Default, Clone, Copy)]
pub struct EncodeStats {
    /// Bind groups created during this call (0 in steady state).
    pub bind_groups_created: u64,
    /// Draw calls encoded (always 1 per image on success).
    pub draw_calls: u32,
}

/// Driver-owned per-device resources the candidate borrows: layout,
/// shader, samplers, and one cached bind group per resident generation.
pub struct DeviceHandles {
    layout: wgpu::BindGroupLayout,
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    lut_sampler: wgpu::Sampler,
    current: Option<(Generation, wgpu::BindGroup)>,
    stats: EncodeStats,
}

impl DeviceHandles {
    /// Create the shared set once per device; the experiment owns it, the
    /// candidate only borrows.
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = super::pipeline::create_bind_layout(device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("spike-image-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("image.wgsl").into()),
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spike-image-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let lut_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("spike-image-lut-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        Self {
            layout,
            shader,
            sampler,
            lut_sampler,
            current: None,
            stats: EncodeStats::default(),
        }
    }

    /// The shared shader module the driver compiles pipelines from.
    pub fn shader(&self) -> &wgpu::ShaderModule {
        &self.shader
    }

    /// The shared bind group layout.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// Bind group for the current resident generation, rebuilt only when
    /// the generation changes; creation is counted.
    pub fn bind_group_for(
        &mut self,
        device: &wgpu::Device,
        preparer: &ImagePreparer,
    ) -> Result<&wgpu::BindGroup, String> {
        let generation = preparer.generation();
        if self.current.as_ref().is_none_or(|(g, _)| *g != generation) {
            let resident = preparer
                .resident()
                .ok_or_else(|| "prepare has not run".to_string())?;
            let params = preparer
                .params_buffer()
                .ok_or_else(|| "prepare has not run".to_string())?;
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("spike-image-bg"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: params,
                            offset: 0,
                            size: None,
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&resident.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&self.lut_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&resident.lut_view),
                    },
                ],
            });
            self.current = Some((generation, bg));
            self.stats.bind_groups_created += 1;
        }
        Ok(self
            .current
            .as_ref()
            .map_or_else(|| self.unused(), |(_, b)| b))
    }

    fn unused(&self) -> &wgpu::BindGroup {
        unreachable!("bind group existence checked above")
    }

    /// Reset per-call counters, returning what this call used.
    pub fn take_stats(&mut self) -> EncodeStats {
        let stats = self.stats;
        self.stats = EncodeStats::default();
        stats
    }
}

/// Encode the prepared image into the caller's pass.
///
/// Exactly one `draw(0..6)` is added; bind group creation is counted so
/// steady state proves zero.
pub fn encode_image(
    preparer: &ImagePreparer,
    pass: &mut wgpu::RenderPass<'_>,
    device: &wgpu::Device,
    handles: &mut DeviceHandles,
    pipeline: &wgpu::RenderPipeline,
) -> Result<EncodeStats, String> {
    if preparer.resident().is_none() || preparer.params().is_none() {
        return Err("prepare has not run".into());
    }
    let bind_group = handles.bind_group_for(device, preparer)?;
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..6, 0..1);
    let mut stats = handles.take_stats();
    stats.draw_calls = 1;
    Ok(stats)
}
