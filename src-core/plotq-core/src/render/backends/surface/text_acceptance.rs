//! Test-only T3 control and snapshots of the exact presented texture.

use super::{PresentOutcome, SurfaceRenderer};
use crate::render::primitives::text::{TextBatchRequest, TextBatchTransaction, TextResources};
use crate::render::{RenderError, RenderImage};
use crate::text::TextService;

#[derive(Default)]
pub(super) struct Hooks {
    pub(super) request: Option<TextBatchRequest>,
    pub(super) t3: Option<TextResources>,
    capture: bool,
    image: Option<RenderImage>,
}

impl SurfaceRenderer<'_> {
    /// Draw the T3 control through the same acquisition, clear, and present path.
    #[doc(hidden)]
    pub fn draw_t3_for_acceptance(
        &mut self,
        request: TextBatchRequest,
        service: &mut TextService,
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_t3_acceptance_inner(request, service, false)
            .map(|(outcome, _)| outcome)
    }

    #[doc(hidden)]
    pub fn draw_t3_timed_for_acceptance(
        &mut self,
        request: TextBatchRequest,
        service: &mut TextService,
    ) -> Result<(PresentOutcome, super::SurfaceTiming), RenderError> {
        self.draw_t3_acceptance_inner(request, service, true)
    }

    fn draw_t3_acceptance_inner(
        &mut self,
        request: TextBatchRequest,
        service: &mut TextService,
        timed: bool,
    ) -> Result<(PresentOutcome, super::SurfaceTiming), RenderError> {
        self.text_acceptance.request = Some(request);
        let result = self.draw_frame_inner(&[], &[], None, timed, Some(service));
        self.text_acceptance.request = None;
        result
    }

    pub(super) fn prepare_t3_for_acceptance(
        &mut self,
        request: TextBatchRequest,
        service: &mut TextService,
    ) -> Result<TextBatchTransaction, RenderError> {
        let (width, height) = (self.config.width, self.config.height);
        let resources = match &mut self.text_acceptance.t3 {
            Some(resources) => {
                if (resources.width(), resources.height()) != (width, height) {
                    resources.resize(&self.queue, width, height);
                }
                resources
            }
            slot => slot.insert(TextResources::new(
                &self.device,
                &self.queue,
                self.config.format,
                width,
                height,
            )?),
        };
        let mut batch = TextBatchTransaction::new(request);
        batch.prepare(resources, service, &self.device, &self.queue)?;
        Ok(batch)
    }

    /// Request one snapshot; performance samples leave this disabled.
    #[doc(hidden)]
    pub fn request_snapshot_for_acceptance(&mut self) {
        self.text_acceptance.image = None;
        self.text_acceptance.capture = true;
    }

    /// Take the RGBA image from the last requested snapshot.
    #[doc(hidden)]
    pub fn take_snapshot_for_acceptance(&mut self) -> Option<RenderImage> {
        self.text_acceptance.image.take()
    }

    pub(super) fn capture_for_acceptance(
        &mut self,
        texture: &wgpu::Texture,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::Buffer>, RenderError> {
        if !std::mem::take(&mut self.text_acceptance.capture) {
            return Ok(None);
        }
        if !self.config.usage.contains(wgpu::TextureUsages::COPY_SRC) {
            return Err(RenderError::Readback(
                "surface does not support COPY_SRC".into(),
            ));
        }
        let stride = stride(self.config.width);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("PlotQ acceptance surface snapshot"),
            size: u64::from(stride) * u64::from(self.config.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        Ok(Some(buffer))
    }

    pub(super) fn read_capture_for_acceptance(
        &mut self,
        buffer: wgpu::Buffer,
    ) -> Result<(), RenderError> {
        let timeout = crate::render::core::clock::Duration::from_secs(10);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(timeout),
            })
            .map_err(|e| RenderError::Poll(e.to_string()))?;
        rx.recv_timeout(timeout)
            .map_err(|e| RenderError::Readback(e.to_string()))?
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|e| RenderError::Readback(e.to_string()))?;
        let (width, height) = (self.config.width, self.config.height);
        let mut rgba: Vec<_> = mapped
            .chunks_exact(stride(width) as usize)
            .flat_map(|row| row[..width as usize * 4].iter().copied())
            .collect();
        if self.config.format == wgpu::TextureFormat::Bgra8UnormSrgb {
            for pixel in rgba.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
        }
        self.text_acceptance.image = Some(RenderImage {
            width,
            height,
            rgba,
        });
        Ok(())
    }
}

fn stride(width: u32) -> u32 {
    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    (width * 4).div_ceil(alignment) * alignment
}
