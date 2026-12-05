//! Explicit profiling endpoint. Normal draw never waits, stamps or reads queries.
use super::CompositionResources;
use crate::render::chart::figure::{FigureFrame, FigureFrameReceipt};
use crate::render::core::clock::{Duration, Instant};
use crate::render::{OffscreenRenderer, RenderError};
use crate::text::TextService;

/// Separate endpoints; the wait includes GPU work and must not be added to it.
#[derive(Clone, Copy, Debug)]
pub struct CompositionTiming {
    /// CPU preparation, encoding and submission including diagnostic stamps.
    pub cpu_submit: Duration,
    /// Wait for this exact frame's completion, including scheduler/wake latency.
    pub completion_wait: Duration,
    /// Native GPU upload/compute/graphics/resolve range; no pixel readback.
    pub gpu_frame: Duration,
    /// Separate query resolve/copy/map operation, excluded from GPU frame range.
    pub timestamp_read: Duration,
}

impl OffscreenRenderer {
    /// Diagnostic-only stamped completion measurement, separate from unprobed
    /// CPU samples. Unsupported timestamp devices return an explicit error.
    pub fn draw_composition_stamped(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: CompositionResources<'_>,
    ) -> Result<(FigureFrameReceipt, CompositionTiming), RenderError> {
        self.ensure_timestamp_probe()?;
        let queries = self
            .timestamp_probe
            .as_ref()
            .ok_or_else(|| RenderError::Poll("missing timestamp probe".into()))?
            .query_set
            .clone();
        let started = Instant::now();
        let receipt =
            self.draw_composition_transaction(frame, service, resources, None, Some(&queries))?;
        let cpu_submit = started.elapsed();
        let completion_wait = self.wait_last_draw()?;
        let started = Instant::now();
        let gpu_frame = self
            .read_gpu_draw_timestamp()?
            .ok_or_else(|| RenderError::Poll("timestamp period unavailable".into()))?;
        Ok((
            receipt,
            CompositionTiming {
                cpu_submit,
                completion_wait,
                gpu_frame,
                timestamp_read: started.elapsed(),
            },
        ))
    }
}
