//! Experiment device: adapter, device, queue, pipeline and target attachments.
//!
//! The device is created once per run. Attachments follow the product's ordered
//! route: `Rgba8Unorm` colour at MSAA4 with a single-sample resolve,
//! `Depth32Float` at MSAA4, cleared with the premultiplied background. A resize
//! recreates the attachments and keeps the device, queue and pipeline.

use crate::candidate::encode::{DrawRoute, EncodeStats, FillDraw, encode_frame};
use crate::candidate::pipeline::{
    COLOR_FORMAT, DEPTH_FORMAT, SAMPLE_COUNT, UNIFORM_SLOT_BYTES, create_bind_group_layout,
    create_pipeline,
};
use crate::candidate::request::FillError;

/// One submitted fill frame's counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameReport {
    /// Encode counters.
    pub encode: EncodeStats,
    /// Target bytes reserved by the attachments.
    pub target_bytes: u64,
    /// Colour passes encoded.
    pub color_passes: u32,
    /// Resolves encoded.
    pub resolves: u32,
}

/// One pipeline per draw route, so a frame can switch routes without rebuilding.
struct Pipelines {
    hardware_indexed: wgpu::RenderPipeline,
    storage_pull: wgpu::RenderPipeline,
    expanded: wgpu::RenderPipeline,
}

impl Pipelines {
    fn build(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Result<Self, FillError> {
        Ok(Self {
            hardware_indexed: create_pipeline(device, layout, DrawRoute::HardwareIndexed)?,
            storage_pull: create_pipeline(device, layout, DrawRoute::StoragePull)?,
            expanded: create_pipeline(device, layout, DrawRoute::Expanded)?,
        })
    }

    fn get(&self, route: DrawRoute) -> &wgpu::RenderPipeline {
        match route {
            DrawRoute::HardwareIndexed => &self.hardware_indexed,
            DrawRoute::StoragePull => &self.storage_pull,
            DrawRoute::Expanded => &self.expanded,
        }
    }
}

/// Experiment device plus its ordered fill target.
pub struct FillDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    pipelines: Pipelines,
    layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    uniform_capacity: u64,
    color_msaa_view: wgpu::TextureView,
    color_resolved: wgpu::Texture,
    color_resolved_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    width: u32,
    height: u32,
    background: [u8; 4],
    last_submission: Option<wgpu::SubmissionIndex>,
}

impl FillDevice {
    /// Create a hardware adapter, device, pipeline and attachments.
    ///
    /// # Errors
    ///
    /// [`FillError::Pipeline`] when no hardware adapter exists or the device
    /// cannot be created.
    pub fn new(width: u32, height: u32, background: [u8; 4]) -> Result<Self, FillError> {
        if width == 0 || height == 0 {
            return Err(FillError::Pipeline("zero-sized target".into()));
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
        let adapter = adapters
            .into_iter()
            .find(|adapter| {
                matches!(
                    adapter.get_info().device_type,
                    wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                )
            })
            .ok_or_else(|| FillError::Pipeline("no hardware adapter".into()))?;
        let adapter_info = adapter.get_info();
        let features = adapter.get_texture_format_features(COLOR_FORMAT);
        let allowed = features
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
            && features
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
        if !allowed {
            return Err(FillError::Pipeline(
                "adapter cannot resolve MSAA4 Rgba8Unorm".into(),
            ));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("PlotQ fill spike device"),
            ..Default::default()
        }))
        .map_err(|error| FillError::Pipeline(error.to_string()))?;
        let layout = create_bind_group_layout(&device);
        let pipelines = Pipelines::build(&device, &layout)?;
        let uniform_capacity = UNIFORM_SLOT_BYTES * 4096;
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ fill uniforms"),
            size: uniform_capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (color_msaa_view, color_resolved, color_resolved_view, depth_view) =
            create_attachments(&device, width, height);
        Ok(Self {
            device,
            queue,
            adapter_info,
            pipelines,
            layout,
            uniform_buffer,
            uniform_capacity,
            color_msaa_view,
            color_resolved,
            color_resolved_view,
            depth_view,
            width,
            height,
            background,
            last_submission: None,
        })
    }

    /// Adapter identity recorded in every run manifest.
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Bind group layout the pipeline reads.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// Uniform buffer the fill bind group binds.
    ///
    /// This is the only uniform buffer a frame may use. `prepare` builds every
    /// artist's bind group against it and `draw_frame` writes the blocks into
    /// it, so a caller that created its own buffer would bind one buffer and
    /// populate another. That mistake is what the R2 review found in the
    /// benchmark stage; the accessor exists so the two paths cannot diverge.
    pub fn uniform_buffer(&self) -> &wgpu::Buffer {
        &self.uniform_buffer
    }

    /// Capacity of [`Self::uniform_buffer`] in bytes.
    pub fn uniform_capacity(&self) -> u64 {
        self.uniform_capacity
    }

    /// Device the candidate modules borrow.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Queue the candidate modules borrow.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Target size in physical pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Background in straight sRGB8.
    pub fn background(&self) -> [u8; 4] {
        self.background
    }

    /// Replace the background clear value.
    pub fn set_background(&mut self, background: [u8; 4]) {
        self.background = background;
    }

    /// Recreate the attachments at a new size; device, queue and pipeline
    /// survive.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (color_msaa_view, color_resolved, color_resolved_view, depth_view) =
            create_attachments(&self.device, width, height);
        self.color_msaa_view = color_msaa_view;
        self.color_resolved = color_resolved;
        self.color_resolved_view = color_resolved_view;
        self.depth_view = depth_view;
        self.width = width;
        self.height = height;
    }

    /// Encode and submit one ordered fill frame on the indexed route.
    ///
    /// The pass clears the colour and depth attachments once, then encodes
    /// every artist in the order given, binding each artist's own bind group.
    ///
    /// # Errors
    ///
    /// [`FillError::LimitExceeded`] when the frame needs more uniform blocks
    /// than the buffer holds, and [`FillError::AllocationFailed`] when an
    /// artist has no bind group yet.
    pub fn draw_frame(
        &mut self,
        route: DrawRoute,
        artists: &[FillDraw<'_>],
    ) -> Result<FrameReport, FillError> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ fill frame encoder"),
            });
        let clear = encoded_clear(self.background);
        let encode;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ fill ordered pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_msaa_view,
                    depth_slice: None,
                    resolve_target: Some(&self.color_resolved_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            encode = encode_frame(
                &self.queue,
                &mut pass,
                self.pipelines.get(route),
                &self.uniform_buffer,
                self.uniform_capacity,
                route,
                artists,
            )?;
        }
        let submission = self.queue.submit([encoder.finish()]);
        self.last_submission = Some(submission);
        Ok(FrameReport {
            encode,
            target_bytes: target_bytes(self.width, self.height),
            color_passes: 1,
            resolves: 1,
        })
    }

    /// Wait for the most recent submission with a bounded timeout.
    ///
    /// # Errors
    ///
    /// [`FillError::Pipeline`] when no frame was submitted or the wait times
    /// out.
    pub fn wait(&self, timeout: std::time::Duration) -> Result<(), FillError> {
        let submission = self
            .last_submission
            .clone()
            .ok_or_else(|| FillError::Pipeline("no submission to wait for".into()))?;
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(timeout),
            })
            .map(|_| ())
            .map_err(|error| FillError::Pipeline(format!("wait failed: {error:?}")))
    }

    /// Copy the resolved target and return the stored premultiplied encoded
    /// bytes.
    ///
    /// Diagnostic only: it allocates a staging buffer, submits and waits, so it
    /// must stay outside every measured endpoint.
    ///
    /// # Errors
    ///
    /// [`FillError::Pipeline`] when the copy or the map fails.
    pub fn readback_premultiplied(&self) -> Result<Vec<u8>, FillError> {
        let unpadded = self.width as usize * 4;
        let padded = unpadded.div_ceil(256) * 256;
        let size = (padded as u64) * u64::from(self.height);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ fill readback staging"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ fill readback encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color_resolved,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let slice = staging.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .map_err(|error| FillError::Pipeline(format!("poll failed: {error:?}")))?;
        receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|error| FillError::Pipeline(format!("map channel: {error}")))?
            .map_err(|error| FillError::Pipeline(format!("map failed: {error:?}")))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| FillError::Pipeline(format!("map range failed: {error:?}")))?;
        let mut out = Vec::with_capacity(unpadded * self.height as usize);
        for row in 0..self.height as usize {
            let start = row * padded;
            out.extend_from_slice(&mapped[start..start + unpadded]);
        }
        drop(mapped);
        staging.unmap();
        Ok(out)
    }

    /// Copy the resolved target and return straight RGBA8.
    ///
    /// This is the single export boundary that divides the stored channels by
    /// alpha. A fully transparent background resolves to zero alpha, and the
    /// straight export zeroes its RGB like the product's
    /// `render/core/target/export.rs` does, so the comparison never sees a
    /// leftover colour outside the fill.
    ///
    /// # Errors
    ///
    /// Same as [`Self::readback_premultiplied`].
    pub fn readback_straight(&self) -> Result<Vec<u8>, FillError> {
        let stored = self.readback_premultiplied()?;
        Ok(demultiply(&stored))
    }
}

fn create_attachments(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (
    wgpu::TextureView,
    wgpu::Texture,
    wgpu::TextureView,
    wgpu::TextureView,
) {
    let extent = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let color_msaa = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("PlotQ fill MSAA color"),
        size: extent,
        mip_level_count: 1,
        sample_count: SAMPLE_COUNT,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let color_msaa_view = color_msaa.create_view(&wgpu::TextureViewDescriptor::default());
    let color_resolved = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("PlotQ fill resolved color"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_resolved_view = color_resolved.create_view(&wgpu::TextureViewDescriptor::default());
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("PlotQ fill depth"),
        size: extent,
        mip_level_count: 1,
        sample_count: SAMPLE_COUNT,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
    (
        color_msaa_view,
        color_resolved,
        color_resolved_view,
        depth_view,
    )
}

/// Target bytes reserved by the three attachments at MSAA4.
pub const fn target_bytes(width: u32, height: u32) -> u64 {
    width as u64 * height as u64 * 36
}

/// Convert a straight sRGB8 background to the target's encoded clear.
pub fn encoded_clear([r, g, b, a]: [u8; 4]) -> wgpu::Color {
    let alpha = f64::from(a) / 255.0;
    let channel = |value: u8| f64::from(value) / 255.0 * alpha;
    wgpu::Color {
        r: channel(r),
        g: channel(g),
        b: channel(b),
        a: alpha,
    }
}

/// Divide the stored premultiplied channels by alpha exactly once.
pub fn demultiply(stored: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(stored.len());
    for texel in stored.as_chunks::<4>().0 {
        let alpha = texel[3];
        if alpha == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        let scale = 255.0 / f32::from(alpha);
        for channel in &texel[..3] {
            let value = (f32::from(*channel) * scale).round().clamp(0.0, 255.0);
            out.push(value as u8);
        }
        out.push(alpha);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{demultiply, encoded_clear, target_bytes};

    #[test]
    fn opaque_background_clear_is_the_straight_value() {
        let clear = encoded_clear([255, 128, 0, 255]);
        assert!((clear.r - 1.0).abs() < 1e-9);
        assert!((clear.g - 128.0 / 255.0).abs() < 1e-9);
        assert!(clear.b.abs() < 1e-9);
        assert!((clear.a - 1.0).abs() < 1e-9);
    }

    #[test]
    fn transparent_background_clears_to_zero() {
        let clear = encoded_clear([255, 128, 0, 0]);
        assert_eq!(clear.r, 0.0);
        assert_eq!(clear.a, 0.0);
    }

    #[test]
    fn demultiply_divides_once_and_zeroes_transparent_pixels() {
        let stored = [128, 64, 32, 128, 9, 9, 9, 0];
        let straight = demultiply(&stored);
        assert!((i32::from(straight[0]) - 255).abs() <= 1);
        assert!((i32::from(straight[1]) - 128).abs() <= 1);
        assert!((i32::from(straight[2]) - 64).abs() <= 1);
        assert_eq!(straight[3], 128);
        assert_eq!(&straight[4..8], &[0, 0, 0, 0]);
    }

    #[test]
    fn target_bytes_match_the_ordered_route() {
        assert_eq!(target_bytes(800, 600), 800 * 600 * 36);
    }
}
