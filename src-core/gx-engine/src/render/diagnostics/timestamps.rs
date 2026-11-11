use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use super::super::{OffscreenRenderer, ReadbackTiming, RenderError, RenderImage};
use crate::render::line::LineRenderRequest;

/// GPU timestamp durations for one stamped diagnostic frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuTiming {
    /// GPU time between timestamp 0 and 1 around the render pass.
    pub draw: Duration,
    /// GPU time between timestamp 2 and 3 around the texture copy.
    pub copy: Duration,
}

/// Split-path CPU phases plus optional GPU timestamps.
#[derive(Debug, Default)]
pub struct SplitTiming {
    /// CPU time packing, uploading and submitting the draw.
    pub draw_submit: Duration,
    /// CPU wait for the draw submission.
    pub draw_wait: Duration,
    /// Existing readback phase timings.
    pub readback: ReadbackTiming,
    /// GPU timestamps, absent when the device or queue does not support them.
    pub gpu: Option<GpuTiming>,
    /// CPU time for the extra resolve/copy/map submission that reads timestamps.
    pub timestamp_read: Duration,
}

/// Lazily allocated timestamp resources. Diagnostic only.
pub(in crate::render) struct TimestampProbe {
    pub(in crate::render) query_set: wgpu::QuerySet,
    pub(in crate::render) resolve: wgpu::Buffer,
    pub(in crate::render) staging: wgpu::Buffer,
    pub(in crate::render) period_ns: f32,
}

impl OffscreenRenderer {
    /// Whether the device was created with timestamp-query support.
    pub fn supports_timestamps(&self) -> bool {
        self.timestamp_support
    }

    /// Diagnostic: draw, wait for draw completion, read back, then resolve GPU
    /// timestamps around the render pass and the texture copy.
    ///
    /// The resolve submission happens after both measured CPU waits, so it does
    /// not inflate `draw_wait` or the readback phases. Its own cost is returned
    /// separately as [`SplitTiming::timestamp_read`].
    pub fn draw_readback_split_stamped(
        &mut self,
        request: LineRenderRequest<'_>,
    ) -> Result<(RenderImage, SplitTiming), RenderError> {
        self.draw_readback_split_stamped_repeat(request, 1)
    }

    /// Diagnostic: stamped split readback for `repeat` draws in one pass.
    pub fn draw_readback_split_stamped_repeat(
        &mut self,
        request: LineRenderRequest<'_>,
        repeat: u32,
    ) -> Result<(RenderImage, SplitTiming), RenderError> {
        self.draw_readback_split_stamped_inner(request, repeat)
    }

    fn draw_readback_split_stamped_inner(
        &mut self,
        request: LineRenderRequest<'_>,
        repeat: u32,
    ) -> Result<(RenderImage, SplitTiming), RenderError> {
        self.ensure_timestamp_probe()?;
        let query_set = self
            .timestamp_probe
            .as_ref()
            .ok_or_else(|| RenderError::Poll("timestamp probe was not created".into()))?
            .query_set
            .clone();
        let draw_submit = self.draw_with_timestamps_repeat(request, &query_set, repeat)?;
        let wait_started = Instant::now();
        self.wait_last_draw()?;
        let draw_wait = wait_started.elapsed();
        let (image, readback) = self.readback_timed_stamped(&query_set)?;
        let stamp_started = Instant::now();
        let gpu = self.read_gpu_timestamps()?;
        let timestamp_read = stamp_started.elapsed();
        Ok((
            image,
            SplitTiming {
                draw_submit,
                draw_wait,
                readback,
                gpu,
                timestamp_read,
            },
        ))
    }

    fn ensure_timestamp_probe(&mut self) -> Result<(), RenderError> {
        if !self.timestamp_support {
            return Err(RenderError::Poll(
                "timestamp queries are unsupported on this device".into(),
            ));
        }
        if self.timestamp_probe.is_none() {
            let query_set = self.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("GX timestamp queries"),
                ty: wgpu::QueryType::Timestamp,
                count: 4,
            });
            let size = 4 * 8;
            let resolve = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("GX timestamp resolve"),
                size,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("GX timestamp staging"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.timestamp_probe = Some(TimestampProbe {
                query_set,
                resolve,
                staging,
                period_ns: self.queue.get_timestamp_period(),
            });
        }
        Ok(())
    }

    fn read_gpu_timestamps(&mut self) -> Result<Option<GpuTiming>, RenderError> {
        let Some(probe) = self.timestamp_probe.as_ref() else {
            return Ok(None);
        };
        if probe.period_ns <= 0.0 {
            return Ok(None);
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX timestamp resolve encoder"),
            });
        encoder.resolve_query_set(&probe.query_set, 0..4, &probe.resolve, 0);
        encoder.copy_buffer_to_buffer(&probe.resolve, 0, &probe.staging, 0, 4 * 8);
        let submission = self.queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::channel();
        probe
            .staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|error| RenderError::Poll(error.to_string()))?;
        receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|error| RenderError::Readback(error.to_string()))?
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let view = probe
            .staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let mut values = [0_u64; 4];
        let (chunks, _) = view.as_chunks::<8>();
        for (slot, chunk) in values.iter_mut().zip(chunks) {
            *slot = u64::from_le_bytes(*chunk);
        }
        drop(view);
        probe.staging.unmap();
        let period = f64::from(probe.period_ns);
        let draw_ticks = values[1].wrapping_sub(values[0]);
        let copy_ticks = values[3].wrapping_sub(values[2]);
        Ok(Some(GpuTiming {
            draw: Duration::from_nanos((draw_ticks as f64 * period) as u64),
            copy: Duration::from_nanos((copy_ticks as f64 * period) as u64),
        }))
    }
}
