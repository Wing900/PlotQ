//! Color, depth and resolve attachments owned by one depth route size.

use crate::render::core::clock::Duration;
use std::sync::mpsc;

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
            label: Some("PlotQ depth MSAA color"),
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
            label: Some("PlotQ depth resolved color"),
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
            label: Some("PlotQ depth attachment"),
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
    /// The resolved bytes are sRGB-encoded values in the target's
    /// [`crate::render::core::target::ColorRepresentation`]: the MSAA resolve averages
    /// each channel of the four samples, with no alpha division. This allocates
    /// a staging buffer, submits and waits. It must stay outside any measured
    /// draw endpoint.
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
            label: Some("PlotQ depth readback staging"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("PlotQ depth readback encoder"),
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

/// Convert one tightly packed stored image to straight RGBA8.
///
/// This is the conversion for a premultiplied target: the encoded channels are
/// divided by the stored alpha once, and a zero alpha becomes `(0, 0, 0, 0)`,
/// the straight color that carries no information.
///
/// The division runs in the encoded domain, which is the exact inverse of what
/// the fragment stage stored. It is valid only for encoded premultiplied
/// values; a linear premultiplied buffer must be divided before it is encoded.
/// A straight target needs no division, so
/// [`crate::render::core::target::ExportMode::for_representation`] chooses whether
/// this runs. Callers must not demultiply a second time.
pub(crate) fn demultiply_stored(rgba: &[u8]) -> Vec<u8> {
    let mut straight = rgba.to_vec();
    for pixel in straight.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            pixel[0] = 0;
            pixel[1] = 0;
            pixel[2] = 0;
            continue;
        }
        for channel in &mut pixel[..3] {
            // A premultiplied channel can never exceed alpha. The MSAA4 resolve
            // averages four independently blended samples, so a resolved byte
            // can land one count above its resolved alpha. Clamping to alpha
            // before the divide keeps the recovered straight value in range and
            // stops a low-alpha edge pixel from saturating to 255.
            let stored = u32::from(*channel).min(alpha);
            let scaled = (stored * 255 + alpha / 2) / alpha;
            *channel = scaled.min(255) as u8;
        }
    }
    straight
}

#[cfg(test)]
mod tests {
    use super::demultiply_stored;

    #[test]
    fn zero_alpha_becomes_transparent_black() {
        let stored = [17_u8, 200, 3, 0];
        assert_eq!(demultiply_stored(&stored), vec![0, 0, 0, 0]);
    }

    #[test]
    fn opaque_pixels_pass_through_unchanged() {
        let stored = [10_u8, 20, 30, 255, 200, 100, 0, 255];
        assert_eq!(demultiply_stored(&stored), stored.to_vec());
    }

    #[test]
    fn half_alpha_doubles_the_encoded_channels() {
        // A straight 128 stored at alpha 128 is 64; the inverse recovers 128.
        let stored = [64_u8, 32, 0, 128];
        assert_eq!(demultiply_stored(&stored), vec![128, 64, 0, 128]);
    }

    #[test]
    fn demultiply_saturates_instead_of_wrapping() {
        // A stored channel above its alpha is a malformed value; it clamps.
        let stored = [255_u8, 0, 0, 1];
        assert_eq!(demultiply_stored(&stored), vec![255, 0, 0, 1]);
    }

    #[test]
    fn demultiply_recovers_what_the_premultiply_kept() {
        // Premultiplying an 8-bit channel by alpha loses information, so the
        // inverse is exact only up to the quantization step the forward
        // multiply introduced. The bound is one step of `1 / alpha` bytes,
        // which is what a round trip can promise.
        for alpha in [1_u8, 2, 64, 128, 254, 255] {
            for straight in [0_u8, 1, 77, 128, 200, 255] {
                let stored = ((u32::from(straight) * u32::from(alpha) + 127) / 255) as u8;
                let image = [stored, 0, 0, alpha];
                let recovered = demultiply_stored(&image)[0];
                let step = i32::from((255_u32 / u32::from(alpha)) as u8).max(1);
                let error = (i32::from(recovered) - i32::from(straight)).abs();
                assert!(
                    error <= step,
                    "alpha {alpha} straight {straight} stored {stored} recovered {recovered} step {step}"
                );
            }
        }
    }

    #[test]
    fn demultiply_is_exact_at_full_alpha() {
        for straight in [0_u8, 1, 77, 128, 200, 255] {
            let image = [straight, straight, straight, 255];
            assert_eq!(demultiply_stored(&image), image.to_vec());
        }
    }
}
