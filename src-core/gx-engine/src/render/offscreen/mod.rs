#[cfg(feature = "experimental-composite")]
mod composite;
#[cfg(feature = "experimental-depth")]
mod depth;
mod draw;
#[cfg(all(
    test,
    feature = "experimental-depth",
    feature = "experimental-composite"
))]
mod scheduling_tests;
#[cfg(test)]
mod upload_tests;

use super::{
    Antialiasing, OffscreenRenderer, RenderError, RenderOptions, RendererInfo, TARGET_FORMAT,
    line::LineRenderer, multisample_view, srgb8_to_linear,
};

impl OffscreenRenderer {
    /// Select a hardware DX12 adapter, create device/pipeline and target textures.
    ///
    /// This performs GPU initialization and therefore must not run at import
    /// time of a Python module or in a library constructor.
    pub fn new(options: RenderOptions) -> Result<Self, RenderError> {
        Self::new_with_arena(options, false)
    }

    /// Same as [`Self::new`], optionally routing solid lines through the
    /// shared storage arena.
    ///
    /// The arena is experimental: it keeps the same geometry, draw count and
    /// order and only changes how point, run-id and uniform storage is
    /// organized.
    pub fn new_with_arena(options: RenderOptions, use_arena: bool) -> Result<Self, RenderError> {
        if options.width == 0 || options.height == 0 {
            return Err(RenderError::InvalidSize);
        }
        if options.background_srgb8[3] != 255 {
            return Err(RenderError::UnsupportedTransparency);
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
        let adapter = adapters
            .into_iter()
            .find(|adapter| {
                matches!(
                    adapter.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                )
            })
            .ok_or(RenderError::NoHardwareAdapter)?;
        let adapter_info = adapter.get_info();
        let requests = options.antialiasing.sample_count();
        if requests != 1 {
            let features = adapter.get_texture_format_features(TARGET_FORMAT);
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
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("GX offscreen renderer"),
            required_features: timestamp_features(&adapter),
            ..Default::default()
        }))
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        let timestamp_support = device.features().contains(
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS,
        );
        let line = if use_arena {
            LineRenderer::new_with_arena(&device, TARGET_FORMAT, requests)?
        } else {
            LineRenderer::new(&device, TARGET_FORMAT, requests)?
        };
        let extent = wgpu::Extent3d {
            width: options.width,
            height: options.height,
            depth_or_array_layers: 1,
        };
        let resolved = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX resolved target"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let resolved_view = resolved.create_view(&wgpu::TextureViewDescriptor::default());
        let multisampled = multisample_view(
            &device,
            TARGET_FORMAT,
            options.width,
            options.height,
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
            antialiasing: match options.antialiasing {
                Antialiasing::None => "none".into(),
                Antialiasing::Msaa4 => "msaa4-gpu-resolve".into(),
            },
            mapping:
                "display bottom-left px -> NDC: x=2*x/width-1, y=2*y/height-1; full viewport; row0=top"
                    .into(),
        };
        Ok(Self {
            info,
            device,
            queue,
            line,
            multisampled,
            resolved,
            resolved_view,
            width: options.width,
            height: options.height,
            background: srgb8_to_linear(options.background_srgb8),
            #[cfg(feature = "experimental-depth")]
            background_srgb8: options.background_srgb8,
            readback_staging: None,
            last_draw_submission: None,
            last_draw_cpu: None,
            timestamp_support,
            timestamp_probe: None,
            last_line_stats: None,
            last_frame_stats: None,
            #[cfg(feature = "experimental-composite")]
            composite: None,
            #[cfg(feature = "experimental-composite")]
            last_composite_report: None,
            #[cfg(feature = "experimental-depth")]
            depth: None,
            #[cfg(feature = "experimental-depth")]
            last_depth_report: None,
            #[cfg(feature = "experimental-depth")]
            transparent_strategy: crate::render::depth::TransparentStrategy::default(),
        })
    }
}

fn timestamp_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let available = adapter.features();
    let mut requested = wgpu::Features::empty();
    if available.contains(wgpu::Features::TIMESTAMP_QUERY) {
        requested |= wgpu::Features::TIMESTAMP_QUERY;
    }
    if available.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
        requested |= wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    }
    requested
}
