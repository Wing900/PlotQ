use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::render::{OffscreenRenderer, RenderError, RenderImage};

/// Reusable frame-copy storage. No window, scene or clock ownership.
#[derive(Default)]
pub struct FrameReadback {
    staging: Option<wgpu::Buffer>,
    device: Option<wgpu::Device>,
    size: [u32; 2],
    rgba: Vec<u8>,
}
impl FrameReadback {
    /// Read a committed ordinary Figure target, retaining staging and CPU capacity.
    /// Independent legacy depth targets require their own readback entry.
    pub fn read<'a>(&'a mut self, renderer: &OffscreenRenderer) -> Result<&'a [u8], RenderError> {
        if renderer.last_draw_submission.is_none() {
            return Err(RenderError::Readback("no submitted frame".into()));
        }
        let size = [renderer.width, renderer.height];
        if self.size != size || self.device.as_ref() != Some(&renderer.device) {
            self.staging = None;
            self.device = Some(renderer.device.clone());
            self.size = size;
        }
        renderer.readback_into::<false, false>(&mut self.staging, &mut self.rgba, None)?;
        Ok(&self.rgba)
    }
}

/// CPU wall-clock durations for an explicit diagnostic readback.
#[derive(Debug, Default)]
pub struct ReadbackTiming {
    /// Allocate staging, submit the texture copy and request mapping.
    pub prepare: Duration,
    /// Wait for outstanding GPU work and the map callback.
    pub wait: Duration,
    /// Copy mapped bytes into the output and unmap staging.
    pub copy: Duration,
}

impl OffscreenRenderer {
    /// Explicitly copy the rendered target to CPU memory and return RGBA8 bytes.
    ///
    /// The copy is row-aligned to 256 bytes, mapped, waited with a 10 s timeout
    /// and unmapped before returning. This is a verification entry point, not
    /// part of the normal per-frame submit path.
    pub fn readback(&mut self) -> Result<RenderImage, RenderError> {
        self.readback_inner::<false, false, false>(None)
            .map(|(image, _)| image)
    }

    /// Read pixels with wall-clock phase timing for diagnostics.
    pub fn readback_timed(&mut self) -> Result<(RenderImage, ReadbackTiming), RenderError> {
        self.readback_inner::<true, false, false>(None)
    }

    /// Read pixels with phase timing and reuse staging after a successful unmap.
    pub fn readback_timed_reusing(&mut self) -> Result<(RenderImage, ReadbackTiming), RenderError> {
        self.readback_inner::<true, true, false>(None)
    }

    /// Read pixels with phase timing while spinning on the copy submission.
    pub fn readback_timed_spin(&mut self) -> Result<(RenderImage, ReadbackTiming), RenderError> {
        self.readback_inner::<true, false, true>(None)
    }

    /// Read pixels with phase timing and timestamp writes at indices 2 and 3.
    pub(crate) fn readback_timed_stamped(
        &mut self,
        query_set: &wgpu::QuerySet,
    ) -> Result<(RenderImage, ReadbackTiming), RenderError> {
        self.readback_inner::<true, false, false>(Some(query_set))
    }

    fn readback_inner<const TIMED: bool, const REUSE: bool, const SPIN: bool>(
        &mut self,
        query_set: Option<&wgpu::QuerySet>,
    ) -> Result<(RenderImage, ReadbackTiming), RenderError> {
        let mut staging = if REUSE {
            self.readback_staging.take()
        } else {
            None
        };
        let mut rgba = Vec::new();
        let timing = self.readback_into::<TIMED, SPIN>(&mut staging, &mut rgba, query_set)?;
        if REUSE {
            self.readback_staging = staging;
        }
        Ok((
            RenderImage {
                width: self.width,
                height: self.height,
                rgba,
            },
            timing,
        ))
    }

    fn readback_into<const TIMED: bool, const SPIN: bool>(
        &self,
        cache: &mut Option<wgpu::Buffer>,
        rgba: &mut Vec<u8>,
        query_set: Option<&wgpu::QuerySet>,
    ) -> Result<ReadbackTiming, RenderError> {
        if self.readback_needs_frame && self.last_draw_submission.is_none() {
            return Err(RenderError::Readback(
                "resized target has no successful frame".into(),
            ));
        }
        let started = TIMED.then(Instant::now);
        let unpadded = self.width as usize * 4;
        let padded = unpadded
            .checked_add(255)
            .ok_or_else(|| RenderError::Readback("row size overflow".into()))?
            / 256
            * 256;
        let size = (padded as u64)
            .checked_mul(u64::from(self.height))
            .ok_or_else(|| RenderError::Readback("buffer size overflow".into()))?;
        // On an error the local buffer is dropped instead of retaining a pending map.
        let previous = cache.take();
        let staging = previous.unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("PlotQ readback staging"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ readback encoder"),
            });
        if let Some(query_set) = query_set {
            encoder.write_timestamp(query_set, 2);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.resolved,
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
        if let Some(query_set) = query_set {
            encoder.write_timestamp(query_set, 3);
        }
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        let wait_started = TIMED.then(Instant::now);
        if SPIN {
            crate::render::backends::offscreen::diagnostics::wait_spin(&self.device, &submission)?;
        } else {
            self.device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(Duration::from_secs(10)),
                })
                .map_err(|error| RenderError::Poll(error.to_string()))?;
        }
        receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| RenderError::Readback(error.to_string()))?
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let copy_started = TIMED.then(Instant::now);
        let view = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        rgba.clear();
        rgba.reserve(unpadded * self.height as usize);
        for row in view.chunks_exact(padded).take(self.height as usize) {
            rgba.extend_from_slice(&row[..unpadded]);
        }
        drop(view);
        staging.unmap();
        *cache = Some(staging);
        let timing = match (started, wait_started, copy_started) {
            (Some(start), Some(wait), Some(copy)) => ReadbackTiming {
                prepare: wait.duration_since(start),
                wait: copy.duration_since(wait),
                copy: copy.elapsed(),
            },
            _ => ReadbackTiming::default(),
        };
        Ok(timing)
    }
}
