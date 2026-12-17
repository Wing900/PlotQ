#[cfg(all(test, feature = "gpu"))]
mod arena_protocol_tests;
pub(crate) mod axes3d;
#[cfg(feature = "experimental-depth")]
pub mod depth;
#[cfg(feature = "experimental-depth")]
mod depth_frame;
pub(crate) mod diagnostics;
mod draw;
#[cfg(all(feature = "gpu", feature = "text"))]
mod figure;
#[cfg(all(test, feature = "gpu", feature = "text"))]
mod figure_recovery_tests;
mod line3d;
mod renderer;
mod resize;
mod scatter3d;
mod scene3d;
pub use axes3d::Axis3dLabel;
pub use scene3d::Scene3dFrameReceipt;
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
mod scene;
#[cfg(feature = "gpu-text")]
mod text;
// The resident overlay needs the text primitive module, so it is gated on
// `gpu` AND `text`. A `gpu`-only build (lines, fill, image, markers) must not
// pull in the text stack.
#[cfg(all(feature = "gpu", feature = "text"))]
mod resident_text;
#[cfg(test)]
mod upload_tests;

pub use diagnostics::{CompletionTiming, DrawCpuStages, GpuTiming, ObservedWait, SplitTiming};
pub use line3d::Line3dFrameReceipt;
pub use renderer::OffscreenRenderer;
pub use scatter3d::{Scatter3dBlend, Scatter3dFrameReceipt};

use crate::render::{
    Antialiasing, RenderError, RendererConfig, RendererInfo, TARGET_FORMAT, multisample_view,
    primitives::stroke::{LinePipelines, LineRenderer, create_pipelines},
};
use std::sync::Mutex;

/// A GPU device and queue with a bounded cache for the fixed target format.
/// Renderers retain their own handles and may outlive the runtime.
pub struct GpuRuntime {
    // wgpu resource IDs can repeat across independent instances.
    identity: std::sync::Arc<()>,
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    single: Mutex<Option<LinePipelines>>,
    msaa4: Mutex<Option<LinePipelines>>,
}

impl GpuRuntime {
    /// Select a hardware adapter and request one device. Pipelines are created on demand.
    pub fn new() -> Result<Self, RenderError> {
        let instance = super::native_instance()?;
        let adapters = pollster::block_on(instance.enumerate_adapters(super::NATIVE_BACKEND));
        let adapter = adapters
            .into_iter()
            .find(|adapter| {
                matches!(
                    adapter.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                )
            })
            .ok_or(RenderError::NoHardwareAdapter)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("PlotQ offscreen renderer"),
            required_features: offscreen_features(&adapter),
            ..Default::default()
        }))
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        Ok(Self {
            identity: std::sync::Arc::new(()),
            #[cfg(all(feature = "experimental-depth", feature = "text"))]
            instance,
            adapter,
            device,
            queue,
            single: Mutex::new(None),
            msaa4: Mutex::new(None),
        })
    }

    fn line_renderer(&self, aa: Antialiasing) -> Result<LineRenderer, RenderError> {
        let requests = aa.sample_count();
        let slot = match aa {
            Antialiasing::None => &self.single,
            Antialiasing::Msaa4 => &self.msaa4,
        };
        let mut cache = slot
            .lock()
            .map_err(|_| RenderError::DeviceRequest("line pipeline cache poisoned".into()))?;
        if let Some(pipelines) = cache.as_ref() {
            return Ok(LineRenderer::from_pipelines(
                pipelines.clone(),
                TARGET_FORMAT,
                requests,
            ));
        }
        if requests != 1 {
            let features = self.adapter.get_texture_format_features(TARGET_FORMAT);
            let supported = format!(
                "MULTISAMPLE_X4={} MULTISAMPLE_RESOLVE={}",
                features
                    .flags
                    .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4),
                features
                    .flags
                    .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE),
            );
            let allowed = features
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
                && features
                    .flags
                    .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
            if !allowed {
                return Err(RenderError::UnsupportedAntialiasing {
                    requested: requests,
                    supported,
                });
            }
        }
        let pipelines = create_pipelines(&self.device, TARGET_FORMAT, requests)?;
        *cache = Some(pipelines.clone());
        Ok(LineRenderer::from_pipelines(
            pipelines,
            TARGET_FORMAT,
            requests,
        ))
    }
}

impl OffscreenRenderer {
    /// Initialize a dedicated GPU device and a private target.
    pub fn new(config: RendererConfig) -> Result<Self, RenderError> {
        if config.width == 0 || config.height == 0 {
            return Err(RenderError::InvalidSize);
        }
        Self::with_runtime(&GpuRuntime::new()?, config)
    }

    /// Allocate independent targets and mutable frame state on a shared GPU.
    pub fn with_runtime(runtime: &GpuRuntime, config: RendererConfig) -> Result<Self, RenderError> {
        if config.width == 0 || config.height == 0 {
            return Err(RenderError::InvalidSize);
        }
        let limit = runtime.device.limits().max_texture_dimension_2d;
        if config.width > limit || config.height > limit {
            return Err(RenderError::DeviceRequest(format!(
                "target exceeds device dimension limit {limit}"
            )));
        }
        let device = runtime.device.clone();
        let queue = runtime.queue.clone();
        let adapter_info = runtime.adapter.get_info();
        let requests = config.antialiasing.sample_count();
        let timestamp_support = device.features().contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        );
        let mut line = runtime.line_renderer(config.antialiasing)?;
        if config.storage.uses_arena() {
            line.enable_arena(&device);
        }
        #[cfg(feature = "experimental-depth")]
        line.set_instancing(config.instancing);
        let extent = wgpu::Extent3d {
            width: config.width,
            height: config.height,
            depth_or_array_layers: 1,
        };
        let resolved = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("PlotQ resolved target"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[wgpu::TextureFormat::Rgba8Unorm],
        });
        let resolved_view = resolved.create_view(&wgpu::TextureViewDescriptor::default());
        let multisampled = multisample_view(
            &device,
            TARGET_FORMAT,
            config.width,
            config.height,
            requests,
        );
        let info = RendererInfo {
            adapter: adapter_info.name,
            backend: format!("{:?}", adapter_info.backend),
            device_type: format!("{:?}", adapter_info.device_type),
            driver: adapter_info.driver,
            driver_info: adapter_info.driver_info,
            format: format!("{TARGET_FORMAT:?}"),
            sample_count: requests,
            antialiasing: match config.antialiasing {
                Antialiasing::None => "none".into(),
                Antialiasing::Msaa4 => "msaa4-gpu-resolve".into(),
            },
            mapping:
                "display bottom-left px -> NDC: x=2*x/width-1, y=2*y/height-1; full viewport; row0=top"
                    .into(),
        };
        Ok(Self {
            runtime_id: runtime.identity.clone(),
            #[cfg(feature = "text")]
            retained: None,
            #[cfg(feature = "text")]
            backdrop: None,
            #[cfg(all(feature = "experimental-depth", feature = "text"))]
            instance: runtime.instance.clone(),
            #[cfg(all(feature = "experimental-depth", feature = "text"))]
            adapter: runtime.adapter.clone(),
            #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
            scene: None,
            info,
            readback_needs_frame: false,
            device,
            queue,
            line,
            #[cfg(all(feature = "gpu", feature = "text"))]
            figure_rect: None,
            #[cfg(all(feature = "experimental-depth", feature = "text"))]
            figure_alpha: None,
            #[cfg(all(feature = "experimental-depth", feature = "text"))]
            composition_depth: None,
            #[cfg(all(feature = "experimental-depth", feature = "text"))]
            scene3d_pipelines: std::cell::OnceCell::new(),
            #[cfg(all(
                feature = "experimental-depth",
                feature = "text",
                feature = "test-hooks"
            ))]
            composition_failure: None,
            #[cfg(all(feature = "gpu-marker", feature = "text"))]
            figure_marker: None,
            #[cfg(all(feature = "gpu-image", feature = "text"))]
            figure_image: None,
            #[cfg(all(feature = "gpu-fill", feature = "text"))]
            figure_fill: None,
            line3d: Default::default(),
            scatter3d: Default::default(),
            mesh3d: Default::default(),
            axes3d: None,
            multisampled,
            resolved,
            resolved_view,
            width: config.width,
            height: config.height,
            background: crate::render::core::target::encoded_clear(config.background_srgb8),
            background_srgb8: config.background_srgb8,
            readback_staging: None,
            last_draw_submission: None,
            last_draw_cpu: None,
            timestamp_support,
            timestamp_probe: None,
            last_line_stats: None,
            last_frame_stats: None,
            #[cfg(feature = "experimental-depth")]
            depth: None,
            #[cfg(feature = "experimental-depth")]
            last_depth_report: None,
            #[cfg(feature = "experimental-depth")]
            depth_frame_encoded: false,
            #[cfg(feature = "experimental-depth")]
            last_prepare_probe: None,
            #[cfg(feature = "gpu-text")]
            text: None,
            #[cfg(feature = "gpu-text")]
            last_text_stats: None,
            #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
            depth_text: None,
            #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
            depth_resident_text: None,
            #[cfg(all(feature = "gpu", feature = "text"))]
            resident_text: None,
        })
    }
}

fn offscreen_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let available = adapter.features();
    let mut requested = wgpu::Features::empty();
    #[cfg(all(target_os = "macos", feature = "experimental-join-filter"))]
    if adapter.get_info().name == "Apple M3" {
        requested |= available & wgpu::Features::SUBGROUP;
    }
    if available.contains(wgpu::Features::TIMESTAMP_QUERY) {
        requested |= wgpu::Features::TIMESTAMP_QUERY;
    }
    if available.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
        requested |= wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    }
    requested
}
