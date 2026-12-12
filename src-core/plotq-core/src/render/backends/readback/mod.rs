use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use crate::render::{OffscreenRenderer, RenderError, RenderImage};

/// Reusable frame-copy storage. No window, scene or clock ownership.
#[derive(Default)]
pub struct FrameReadback {
    staging: Option<wgpu::Buffer>,
    runtime_id: Option<std::sync::Arc<()>>,
    size: [u32; 2],
    rgba: Vec<u8>,
}

struct SubmittedCopy {
    staging: wgpu::Buffer,
    submission: wgpu::SubmissionIndex,
    receiver: mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
    unpadded: usize,
    padded: usize,
    height: usize,
}

/// Snapshot already queued on the originating device. No canvas borrow remains.
pub struct PendingReadback {
    device: wgpu::Device,
    copy: SubmittedCopy,
    slot: FrameReadback,
}

impl PendingReadback {
    /// Wait for this snapshot, consume the tightly packed RGBA and recover the slot.
    pub fn complete<T>(
        mut self,
        consume: impl FnOnce(&[u8]) -> T,
    ) -> Result<(FrameReadback, T), RenderError> {
        self.copy.resolve::<false, false>(
            &self.device,
            &mut self.slot.staging,
            &mut self.slot.rgba,
            None,
        )?;
        let result = consume(&self.slot.rgba);
        Ok((self.slot, result))
    }
}

impl FrameReadback {
    /// Packed RGBA from the latest completed read. Empty on a new or submitted slot.
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }

    /// Queue a texture copy before the next draw. On success the slot's buffers
    /// move into the snapshot and are returned by PendingReadback::complete.
    pub fn submit(&mut self, renderer: &OffscreenRenderer) -> Result<PendingReadback, RenderError> {
        self.prepare(renderer)?;
        let copy = renderer.submit_copy(&mut self.staging, None)?;
        Ok(PendingReadback {
            device: renderer.device.clone(),
            copy,
            slot: std::mem::take(self),
        })
    }

    /// Read a committed ordinary Figure target, retaining staging and CPU capacity.
    /// Independent legacy depth targets require their own readback entry.
    pub fn read<'a>(&'a mut self, renderer: &OffscreenRenderer) -> Result<&'a [u8], RenderError> {
        self.prepare(renderer)?;
        renderer.readback_into::<false, false>(&mut self.staging, &mut self.rgba, None)?;
        Ok(&self.rgba)
    }

    /// Diagnostic read with reusable buffers. Serialize timestamp probes for this renderer.
    /// Timestamp mode requires a preceding stamped Composition frame.
    pub fn read_profiled<'a>(
        &'a mut self,
        renderer: &OffscreenRenderer,
        spin: bool,
        timestamps: bool,
    ) -> Result<(&'a [u8], ReadbackProfile), RenderError> {
        self.prepare(renderer)?;
        let queries = if timestamps {
            Some(
                renderer
                    .timestamp_probe
                    .as_ref()
                    .ok_or_else(|| RenderError::Readback("no stamped frame".into()))?
                    .query_set
                    .clone(),
            )
        } else {
            None
        };
        let cpu = if spin {
            renderer.readback_into::<true, true>(
                &mut self.staging,
                &mut self.rgba,
                queries.as_ref(),
            )?
        } else {
            renderer.readback_into::<true, false>(
                &mut self.staging,
                &mut self.rgba,
                queries.as_ref(),
            )?
        };
        let started = Instant::now();
        let gpu = if timestamps {
            renderer.read_gpu_timestamp_range(4)?
        } else {
            None
        };
        let timestamp_read = if timestamps {
            started.elapsed()
        } else {
            Duration::ZERO
        };
        Ok((
            &self.rgba,
            ReadbackProfile {
                cpu,
                gpu,
                timestamp_read,
            },
        ))
    }

    fn prepare(&mut self, renderer: &OffscreenRenderer) -> Result<(), RenderError> {
        if renderer.last_draw_submission.is_none() {
            return Err(RenderError::Readback("no submitted frame".into()));
        }
        let size = [renderer.width, renderer.height];
        if self.size != size
            || !self
                .runtime_id
                .as_ref()
                .is_some_and(|id| std::sync::Arc::ptr_eq(id, &renderer.runtime_id))
        {
            self.staging = None;
            self.runtime_id = Some(renderer.runtime_id.clone());
            self.size = size;
        }
        Ok(())
    }
}

/// CPU wall-clock durations for an explicit diagnostic readback.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadbackTiming {
    /// Allocate staging, submit the texture copy and request mapping.
    pub prepare: Duration,
    /// Wait for outstanding GPU work and the map callback.
    pub wait: Duration,
    /// Copy mapped bytes into the output and unmap staging.
    pub copy: Duration,
}

/// Pixel readback CPU stages and optional independent GPU timestamp ranges.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadbackProfile {
    /// CPU prepare/wait/copy phases, excluding timestamp resolve overhead.
    pub cpu: ReadbackTiming,
    /// GPU draw and texture-copy ranges; overlap CPU waits and must not be added to them.
    pub gpu: Option<crate::render::GpuTiming>,
    /// Extra query resolve/map overhead, diagnostic only.
    pub timestamp_read: Duration,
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
        let started = TIMED.then(Instant::now);
        self.submit_copy(cache, query_set)?.resolve::<TIMED, SPIN>(
            &self.device,
            cache,
            rgba,
            started,
        )
    }

    fn submit_copy(
        &self,
        cache: &mut Option<wgpu::Buffer>,
        query_set: Option<&wgpu::QuerySet>,
    ) -> Result<SubmittedCopy, RenderError> {
        if self.readback_needs_frame && self.last_draw_submission.is_none() {
            return Err(RenderError::Readback(
                "resized target has no successful frame".into(),
            ));
        }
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
        Ok(SubmittedCopy {
            staging,
            submission,
            receiver,
            unpadded,
            padded,
            height: self.height as usize,
        })
    }
}

impl SubmittedCopy {
    fn resolve<const TIMED: bool, const SPIN: bool>(
        self,
        device: &wgpu::Device,
        cache: &mut Option<wgpu::Buffer>,
        rgba: &mut Vec<u8>,
        started: Option<Instant>,
    ) -> Result<ReadbackTiming, RenderError> {
        let Self {
            staging,
            submission,
            receiver,
            unpadded,
            padded,
            height,
        } = self;
        let wait_started = TIMED.then(Instant::now);
        if SPIN {
            crate::render::backends::offscreen::diagnostics::wait_spin(device, &submission)?;
        } else {
            device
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
        rgba.reserve(unpadded * height);
        for row in view.chunks_exact(padded).take(height) {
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
