//! Swapchain bridge for the depth route's encoded resolve target.
//!
//! The bridge samples with `textureLoad` at pixel coordinates, so it performs
//! no filtering and no size-dependent sampling math. It encodes exactly one
//! fullscreen draw in its own pass; the depth frame report records it as
//! `present_passes=1`.
//!
//! # Alpha
//!
//! [`DepthPresent::new`] forces the opaque entry point, which is right for a
//! window whose `CompositeAlphaMode` is `Opaque`. That is the only product
//! path. [`DepthPresent::new_with_alpha`] keeps the stored alpha for a
//! `PreMultiplied` window, where the compositor expects a premultiplied frame.
//! The resolve already stores sRGB-encoded premultiplied bytes, so
//! [`crate::render::DEPTH_COLOR_REPRESENTATION`] is the contract the
//! carried-alpha entry point needs; it stays unexercised until a window entry
//! selects it. The offscreen export path is the supported transparent route;
//! see `crate::render::output`.

use crate::render::RenderError;
use crate::render::core::diagnostics::validation::ValidationScope;

/// Whether the bridge forwards the stored alpha or forces it opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PresentAlpha {
    /// Force alpha to 1.0. The window composites opaquely.
    Opaque,
    /// Forward the stored alpha unchanged.
    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "no window entry selects a transparent alpha mode yet"
        )
    )]
    Carried,
}

impl PresentAlpha {
    /// Fragment entry point for one alpha mode and surface format.
    const fn entry_point(self, srgb_surface: bool) -> &'static str {
        match (srgb_surface, self) {
            (true, Self::Opaque) => "fs_srgb",
            (true, Self::Carried) => "fs_srgb_alpha",
            (false, Self::Opaque) => "fs_linear",
            (false, Self::Carried) => "fs_linear_alpha",
        }
    }
}

/// One present bridge per window surface format and alpha mode.
pub(crate) struct DepthPresent {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    bind_group: Option<wgpu::BindGroup>,
}

impl DepthPresent {
    /// Create the layout and pipeline for the configured surface format.
    ///
    /// The bridge forces an opaque result, which matches a window configured
    /// with `CompositeAlphaMode::Opaque`.
    pub(crate) fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
    ) -> Result<Self, RenderError> {
        Self::new_with_alpha(device, surface_format, PresentAlpha::Opaque)
    }

    /// Create the layout and pipeline for one surface format and alpha mode.
    ///
    /// [`PresentAlpha::Carried`] forwards the stored alpha to a
    /// `PreMultiplied` window. No window entry selects it yet: a transparent
    /// window needs a premultiplied frame, so the supported transparent route
    /// is the offscreen export in `crate::render::output`. The entry point
    /// exists so the shader variant is built and validated rather than
    /// unexercised prose.
    ///
    /// # Errors
    ///
    /// [`RenderError::DeviceRequest`] when the shader or pipeline fails
    /// validation.
    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "no window entry selects a transparent alpha mode yet"
        )
    )]
    pub(crate) fn new_with_alpha(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        alpha: PresentAlpha,
    ) -> Result<Self, RenderError> {
        let error_scope = ValidationScope::new(&device);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("PlotQ depth present WGSL"),
            source: wgpu::ShaderSource::Wgsl(include_str!("depth_present.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("PlotQ depth present layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("PlotQ depth present pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let entry_point = alpha.entry_point(surface_format.is_srgb());
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("PlotQ depth present pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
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
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: surface_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = error_scope.finish() {
            return Err(RenderError::DeviceRequest(format!(
                "depth present pipeline: {error}"
            )));
        }
        Ok(Self {
            layout,
            pipeline,
            bind_group: None,
        })
    }

    /// Rebuild the bind group after a route resize.
    pub(crate) fn rebind(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) {
        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("PlotQ depth present bind group"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            }],
        }));
    }

    /// Encode the fullscreen bridge into the already-acquired surface view.
    ///
    /// The pass loads the surface rather than clearing it. The fullscreen
    /// triangle writes every pixel, so the load result is never visible; using
    /// `Load` keeps a transparent frame's untouched pixels at whatever the
    /// compositor already had instead of forcing black.
    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_view: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        let bind_group = self
            .bind_group
            .as_ref()
            .ok_or_else(|| RenderError::Surface("depth present bind group is missing".into()))?;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ depth present pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: surface_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::PresentAlpha;

    #[test]
    fn an_srgb_surface_uses_the_decoding_entry_points() {
        assert_eq!(PresentAlpha::Opaque.entry_point(true), "fs_srgb");
        assert_eq!(PresentAlpha::Carried.entry_point(true), "fs_srgb_alpha");
    }

    #[test]
    fn a_non_srgb_surface_copies_the_encoded_byte() {
        assert_eq!(PresentAlpha::Opaque.entry_point(false), "fs_linear");
        assert_eq!(PresentAlpha::Carried.entry_point(false), "fs_linear_alpha");
    }
}
