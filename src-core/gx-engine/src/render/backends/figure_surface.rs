//! Surface output for the shared Figure transaction. No primitive owns a window.
use crate::render::backends::offscreen::depth::DepthPresent;
use crate::render::chart::figure::{FigureFrame, FigureFrameReceipt, FigureResources};
use crate::render::{OffscreenRenderer, RenderError};
use crate::text::TextService;

/// Window output attached to an existing Figure device and queue.
///
/// The host owns event processing. A surface holds its window handle alive;
/// dropping it releases that reference without affecting offscreen rendering.
pub struct FigureSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    bridge: DepthPresent,
    device: wgpu::Device,
    source: wgpu::Texture,
    reconfigure: bool,
}

impl FigureSurface {
    pub(crate) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::SurfaceTexture,
    ) -> Result<(), RenderError> {
        let view = texture.texture.create_view(&Default::default());
        self.bridge.encode(encoder, &view)
    }

    pub(crate) fn acquire(
        &mut self,
        renderer: &OffscreenRenderer,
    ) -> Result<Option<wgpu::SurfaceTexture>, RenderError> {
        if self.device != renderer.device {
            return Err(RenderError::Surface("foreign Figure device".into()));
        }
        let resized = [self.config.width, self.config.height] != [renderer.width, renderer.height];
        if resized || self.reconfigure {
            self.config.width = renderer.width;
            self.config.height = renderer.height;
            self.surface.configure(&renderer.device, &self.config);
            self.reconfigure = false;
        }
        if self.source != renderer.resolved {
            self.bridge
                .rebind(&renderer.device, &encoded_view(&renderer.resolved));
            self.source = renderer.resolved.clone();
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => Ok(Some(texture)),
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.reconfigure = true;
                Ok(Some(texture))
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                Ok(None)
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.reconfigure = true;
                Ok(None)
            }
            wgpu::CurrentSurfaceTexture::Lost => Err(RenderError::Surface(
                "surface lost; recreate window output".into(),
            )),
            wgpu::CurrentSurfaceTexture::Validation => {
                Err(RenderError::Surface("surface validation failure".into()))
            }
        }
    }
}

impl OffscreenRenderer {
    /// Attach an owned window to this renderer without another GPU device.
    pub fn create_figure_surface(
        &self,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
    ) -> Result<FigureSurface, RenderError> {
        let surface = self
            .instance
            .create_surface(target)
            .map_err(|error| RenderError::Surface(error.to_string()))?;
        let caps = surface.get_capabilities(&self.adapter);
        if !caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            return Err(RenderError::Surface(
                "Figure requires an opaque surface".into(),
            ));
        }
        let mut config = surface
            .get_default_config(&self.adapter, self.width, self.height)
            .ok_or_else(|| RenderError::Surface("adapter cannot present to this window".into()))?;
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        config.present_mode = wgpu::PresentMode::Fifo;
        surface.configure(&self.device, &config);
        let mut bridge = DepthPresent::new(&self.device, config.format)?;
        bridge.rebind(&self.device, &encoded_view(&self.resolved));
        Ok(FigureSurface {
            surface,
            config,
            bridge,
            device: self.device.clone(),
            source: self.resolved.clone(),
            reconfigure: false,
        })
    }

    /// Acquire before preparation, encode presentation in the Figure submission,
    /// then present. Temporary unavailability submits nothing and returns None.
    pub fn draw_figure_on_surface(
        &mut self,
        surface: &mut FigureSurface,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: FigureResources<'_>,
    ) -> Result<Option<FigureFrameReceipt>, RenderError> {
        let Some(texture) = surface.acquire(self)? else {
            return Ok(None);
        };
        let receipt = match self.draw_figure_transaction(
            frame,
            service,
            resources,
            Some((surface, &texture)),
        ) {
            Ok(receipt) => receipt,
            Err(RenderError::FrameBusy) => return Ok(None),
            Err(error) => return Err(error),
        };
        self.queue.present(texture);
        Ok(Some(receipt))
    }
}

// Figure's attachment is sRGB. DepthPresent consumes encoded bytes and handles
// the swapchain transfer function itself. Sampling the default sRGB view here
// would decode twice. The texture declares Rgba8Unorm as a compatible view.
fn encoded_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        format: Some(wgpu::TextureFormat::Rgba8Unorm),
        ..Default::default()
    })
}
