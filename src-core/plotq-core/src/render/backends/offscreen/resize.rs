//! Atomic offscreen attachment replacement, preserving device and pipelines.
use crate::render::{OffscreenRenderer, RenderError, TARGET_FORMAT, multisample_view};
impl OffscreenRenderer {
    /// Replace target attachments; old pixels are invalidated only on success.
    /// Resident text is target-dependent and must be reinitialized explicitly.
    pub fn resize_target(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidSize);
        }
        let limit = self.device.limits().max_texture_dimension_2d;
        if width > limit || height > limit {
            return Err(RenderError::DeviceRequest(format!(
                "target exceeds device dimension limit {limit}"
            )));
        }
        if [width, height] == [self.width, self.height] {
            return Ok(());
        }
        let scope = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let resolved = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PlotQ resized target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[wgpu::TextureFormat::Rgba8Unorm],
        });
        let view = resolved.create_view(&wgpu::TextureViewDescriptor::default());
        let msaa = multisample_view(
            &self.device,
            TARGET_FORMAT,
            width,
            height,
            self.info.sample_count,
        );
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(RenderError::DeviceRequest(error.to_string()));
        }
        self.resolved = resolved;
        self.resolved_view = view;
        self.multisampled = msaa;
        #[cfg(feature = "text")]
        {
            self.retained = None;
            self.backdrop = None;
        }
        self.width = width;
        self.height = height;
        self.last_draw_submission = None;
        self.readback_staging = None;
        self.last_draw_cpu = None;
        self.last_line_stats = None;
        self.last_frame_stats = None;
        self.readback_needs_frame = true;
        #[cfg(all(feature = "gpu", feature = "text"))]
        {
            self.resident_text = None;
        }
        #[cfg(all(feature = "experimental-depth", feature = "text"))]
        {
            self.figure_alpha = None;
            self.composition_depth = None;
            if let Some(pipelines) = self.scene3d_pipelines.get_mut() {
                pipelines.release_transparency_target();
            }
        }
        Ok(())
    }
}
