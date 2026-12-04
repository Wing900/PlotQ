//! Experiment device: adapter, device, queue, pipelines and target
//! attachments.
//!
//! The device is created once per run. Attachments follow the product's ordered
//! route: `Rgba8Unorm` colour at MSAA4 with a single-sample resolve,
//! `Depth32Float` at MSAA4, cleared with the premultiplied background. A resize
//! recreates the attachments and keeps the device, queue and pipelines.

use crate::candidate::encode::{EncodeStats, MarkerDraw, encode_frame};
use crate::candidate::pipeline::{
    COLOR_FORMAT, DEPTH_FORMAT, SAMPLE_COUNT, UNIFORM_STRIDE_BYTES, create_bind_group_layout,
    create_mesh_pipeline, create_sdf_pipeline, create_vertex_buffer_pipeline,
};
use crate::candidate::request::MarkerError;

/// One submitted marker frame's counters.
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

/// Experiment device plus its ordered marker target.
pub struct MarkerDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    sdf_pipeline: wgpu::RenderPipeline,
    vertex_buffer_pipeline: wgpu::RenderPipeline,
    mesh_pipeline: wgpu::RenderPipeline,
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

impl MarkerDevice {
    /// Create a hardware adapter, device, pipelines and attachments.
    ///
    /// # Errors
    ///
    /// [`MarkerError::Pipeline`] when no hardware adapter exists, the adapter
    /// cannot resolve MSAA4 `Rgba8Unorm`, or a pipeline fails validation.
    pub fn new(width: u32, height: u32, background: [u8; 4]) -> Result<Self, MarkerError> {
        if width == 0 || height == 0 {
            return Err(MarkerError::Pipeline("zero-sized target".into()));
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
            .ok_or_else(|| MarkerError::Pipeline("no hardware adapter".into()))?;
        let adapter_info = adapter.get_info();
        let features = adapter.get_texture_format_features(COLOR_FORMAT);
        let allowed = features
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
            && features
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
        if !allowed {
            return Err(MarkerError::Pipeline(
                "adapter cannot resolve MSAA4 Rgba8Unorm".into(),
            ));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("PlotQ marker spike device"),
            ..Default::default()
        }))
        .map_err(|error| MarkerError::Pipeline(error.to_string()))?;
        let layout = create_bind_group_layout(&device);
        let sdf_pipeline = create_sdf_pipeline(&device, &layout)?;
        let vertex_buffer_pipeline = create_vertex_buffer_pipeline(&device, &layout)?;
        let mesh_pipeline = create_mesh_pipeline(&device, &layout)?;
        let uniform_capacity = UNIFORM_STRIDE_BYTES * 4096;
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ marker uniforms"),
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
            sdf_pipeline,
            vertex_buffer_pipeline,
            mesh_pipeline,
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

    /// Bind group layout the pipelines read.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// Uniform buffer the marker bind groups bind.
    pub fn uniform_buffer(&self) -> &wgpu::Buffer {
        &self.uniform_buffer
    }

    /// Uniform buffer capacity in bytes.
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

    /// Recreate the attachments at a new size; device, queue and pipelines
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

    /// Encode and submit one ordered marker frame.
    ///
    /// The pass clears the colour and depth attachments once, then encodes
    /// every Collection in the order given.
    ///
    /// # Errors
    ///
    /// [`MarkerError::Pipeline`] when a pipeline or buffer the arm needs is
    /// missing.
    pub fn draw_frame(
        &mut self,
        artists: &[MarkerDraw<'_>],
        use_vertex_buffer: bool,
        use_mesh: bool,
    ) -> Result<FrameReport, MarkerError> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ marker frame encoder"),
            });
        let clear = encoded_clear(self.background);
        let encode;
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ marker ordered pass"),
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
                &mut pass,
                [self.width as f32, self.height as f32],
                if use_mesh {
                    Some(&self.mesh_pipeline)
                } else {
                    None
                },
                Some(&self.sdf_pipeline),
                Some(&self.vertex_buffer_pipeline),
                use_vertex_buffer,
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
    /// [`MarkerError::Pipeline`] when no frame was submitted or the wait times
    /// out.
    pub fn wait(&self, timeout: std::time::Duration) -> Result<(), MarkerError> {
        let submission = self
            .last_submission
            .clone()
            .ok_or_else(|| MarkerError::Pipeline("no submission to wait for".into()))?;
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(timeout),
            })
            .map(|_| ())
            .map_err(|error| MarkerError::Pipeline(format!("wait failed: {error:?}")))
    }

    /// Copy the resolved target and return the stored premultiplied encoded
    /// bytes.
    ///
    /// Diagnostic only: it allocates a staging buffer, submits and waits, so it
    /// must stay outside every measured endpoint.
    ///
    /// # Errors
    ///
    /// [`MarkerError::Pipeline`] when the copy or the map fails.
    pub fn readback_premultiplied(&self) -> Result<Vec<u8>, MarkerError> {
        let unpadded = self.width as usize * 4;
        let padded = unpadded.div_ceil(256) * 256;
        let size = (padded as u64) * u64::from(self.height);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ marker readback staging"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ marker readback encoder"),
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
            .map_err(|error| MarkerError::Pipeline(format!("poll failed: {error:?}")))?;
        receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .map_err(|error| MarkerError::Pipeline(format!("map channel: {error}")))?
            .map_err(|error| MarkerError::Pipeline(format!("map failed: {error:?}")))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| MarkerError::Pipeline(format!("map range failed: {error:?}")))?;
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
    /// alpha.
    ///
    /// # Errors
    ///
    /// Same as [`Self::readback_premultiplied`].
    pub fn readback_straight(&self) -> Result<Vec<u8>, MarkerError> {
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
        label: Some("PlotQ marker MSAA color"),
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
        label: Some("PlotQ marker resolved color"),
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
        label: Some("PlotQ marker depth"),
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
///
/// A stored channel is clamped to alpha before the division because the MSAA4
/// resolve can land one count above alpha on a low-coverage edge; without the
/// clamp that pixel would export a channel above 255.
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
            let value = f32::from((*channel).min(alpha)) * scale;
            out.push(value.round().clamp(0.0, 255.0) as u8);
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
    fn demultiply_clamps_a_channel_above_alpha() {
        let stored = [200, 100, 0, 100];
        let straight = demultiply(&stored);
        assert_eq!(straight[0], 255);
        assert_eq!(straight[1], 255);
    }

    #[test]
    fn target_bytes_match_the_ordered_route() {
        assert_eq!(target_bytes(800, 600), 800 * 600 * 36);
    }
}
