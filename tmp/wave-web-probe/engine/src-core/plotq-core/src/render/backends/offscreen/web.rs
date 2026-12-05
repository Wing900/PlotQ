//! Browser WebGPU initialisation for the shared Figure renderer.
//!
//! Native construction selects a DX12 adapter synchronously and blocks. A
//! browser cannot block on the page thread, so this module keeps exactly one
//! asynchronous step — `request_adapter` and `request_device` — and then hands
//! the same instance, adapter, device and queue to the shared renderer
//! assembly. Pipeline creation, target textures and support checks therefore
//! stay in one place for both platforms.
//!
//! The module never polls, never blocks and never fabricates a surface: a
//! missing canvas context, an unavailable adapter or a rejected device request
//! is reported as a [`RenderError`].

use crate::render::backends::FigureSurface;
use crate::render::{OffscreenRenderer, RenderError, RendererConfig};

impl OffscreenRenderer {
    /// Open a WebGPU canvas surface and build the renderer that draws into it.
    ///
    /// The returned surface and renderer share one device and queue, so a
    /// browser frame uses the identical Figure transaction as a native one.
    ///
    /// # Errors
    ///
    /// Returns [`RenderError::NoHardwareAdapter`] when the browser exposes no
    /// adapter, [`RenderError::DeviceRequest`] when the device request fails,
    /// and [`RenderError::Surface`] when the canvas cannot present.
    pub async fn open_web_canvas(
        config: RendererConfig,
        canvas: &web_sys::HtmlCanvasElement,
    ) -> Result<(Self, FigureSurface), RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: true,
            })
            .await
            .map_err(|_error| RenderError::NoHardwareAdapter)?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("PlotQ browser renderer"),
                ..Default::default()
            })
            .await
            .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        let renderer = Self::from_adapter(config, instance, adapter, device, queue)?;
        let surface = renderer
            .create_figure_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|error| RenderError::Surface(error.to_string()))?;
        renderer.validation.flush().await?;
        Ok((renderer, surface))
    }

    /// Deliver deferred validation failures to the owning browser session.
    pub fn check_web_validation(&self) -> Result<(), RenderError> {
        self.validation.check()
    }

    /// Resolve lazy pipeline validation without blocking the browser main thread.
    pub fn schedule_web_validation(&self) {
        self.validation.schedule();
    }
}
