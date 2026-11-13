//! Color, depth and resolve attachments owned by one depth route size.

use std::sync::mpsc;
use std::time::Duration;

use crate::render::{RenderError, RenderImage};

/// One size's depth-route attachments.
pub(crate) struct DepthTargets {
    pub(crate) color_msaa_view: wgpu::TextureView,
    pub(crate) color_resolved: wgpu::Texture,
    pub(crate) color_resolved_view: wgpu::TextureView,
    pub(crate) depth_view: wgpu::TextureView,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl DepthTargets {
    /// Create MSAA4 color, MSAA4 depth and single-sample resolve attachments.
    pub(crate) fn new(device: &wgpu::Device, width: u32, height: u32) -> Result<Self, RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidSize);
        }
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let color_msaa = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX depth MSAA color"),
            size: extent,
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let color_msaa_view = color_msaa.create_view(&wgpu::TextureViewDescriptor::default());
        let color_resolved = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX depth resolved color"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_resolved_view =
            color_resolved.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GX depth attachment"),
            size: extent,
            mip_level_count: 1,
            sample_count: 4,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self {
            color_msaa_view,
            color_resolved,
            color_resolved_view,
            depth_view,
            width,
            height,
        })
    }

    /// Bytes reserved by the three attachments (36 B per pixel at MSAA4).
    pub(crate) const fn bytes(&self) -> u64 {
        let pixels = self.width as u64 * self.height as u64;
        pixels * 36
    }

    /// Explicit diagnostic copy of the resolved color target.
    ///
    /// This allocates a staging buffer, submits and waits. It must stay outside
    /// any measured draw endpoint.
    pub(crate) fn readback(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<RenderImage, RenderError> {
        let unpadded = self.width as usize * 4;
        let padded = unpadded
            .checked_add(255)
            .ok_or_else(|| RenderError::Readback("row size overflow".into()))?
            / 256
            * 256;
        let size = (padded as u64)
            .checked_mul(u64::from(self.height))
            .ok_or_else(|| RenderError::Readback("buffer size overflow".into()))?;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GX depth readback staging"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("GX depth readback encoder"),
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
        let submission = queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|error| RenderError::Poll(error.to_string()))?;
        receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| RenderError::Readback(error.to_string()))?
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let view = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let mut rgba = Vec::with_capacity(unpadded * self.height as usize);
        for row in view.chunks_exact(padded).take(self.height as usize) {
            rgba.extend_from_slice(&row[..unpadded]);
        }
        drop(view);
        staging.unmap();
        Ok(RenderImage {
            width: self.width,
            height: self.height,
            rgba,
        })
    }
}
