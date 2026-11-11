use std::time::{Duration, Instant};

use super::super::{
    DrawCpuStages, OffscreenRenderer, RenderError,
    line::{LineRenderRequest, LineTargetInfo},
};
use crate::model::LineId;

impl OffscreenRenderer {
    /// Draw one GPU line into the retained offscreen target.
    ///
    /// The line route prepares/uploads resources, then encodes into one render
    /// pass whose single clear happens here. No readback or completion wait
    /// occurs on this path.
    pub fn draw_line(&mut self, request: LineRenderRequest<'_>) -> Result<(), RenderError> {
        self.draw_frame(&[request])
    }

    /// Wait for the submission created by the most recent draw call.
    ///
    /// This is the primary render-completion endpoint: it waits on the exact
    /// [`wgpu::SubmissionIndex`] returned by `Queue::submit`, with a bounded
    /// timeout. It performs no texture copy, buffer mapping or pixel readback.
    /// A failed or timed-out wait is returned as [`RenderError::Poll`].
    pub fn wait_for_last_draw(&self, timeout: Duration) -> Result<(), RenderError> {
        let submission = self
            .last_draw_submission
            .clone()
            .ok_or_else(|| RenderError::Poll("no draw submission to wait for".into()))?;
        let status = self
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(timeout),
            })
            .map_err(map_poll_error)?;
        ensure_wait_finished(status)
    }

    /// Drop resident GPU buffers for one line.
    pub fn remove_line(&mut self, id: LineId) -> bool {
        self.line.remove_line(id)
    }

    /// Drop all resident line buffers and bind groups.
    pub fn clear_line_resources(&mut self) {
        self.line.clear();
    }

    /// Number of lines with resident GPU state.
    pub fn resident_line_count(&self) -> usize {
        self.line.resident_line_count()
    }

    /// Draw zero or more GPU lines into one frame.
    ///
    /// All lines share one render pass, one clear and the same MSAA target.
    /// The pass is cleared once before any line draw, so previously encoded
    /// lines in this frame remain visible.
    pub fn draw_frame(&mut self, requests: &[LineRenderRequest<'_>]) -> Result<(), RenderError> {
        let target = LineTargetInfo {
            width: self.width,
            height: self.height,
            sample_count: self.info.sample_count,
        };
        let prepare_started = Instant::now();
        let plan = self
            .line
            .prepare_frame(&self.device, &self.queue, target, requests)?;
        let pack = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX line render encoder"),
            });
        {
            let (view, resolve) = match self.multisampled.as_ref() {
                Some(multisampled) => (multisampled, Some(&self.resolved_view)),
                None => (&self.resolved_view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GX line render pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.line.encode(&mut pass, &plan)?;
        }
        let submit_started = Instant::now();
        let submission = self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        self.last_draw_submission = Some(submission);
        self.last_draw_cpu = Some(DrawCpuStages {
            pack,
            write: Duration::ZERO,
            submit,
        });
        Ok(())
    }

    /// Diagnostic: draw one request with timestamp writes around the pass.
    ///
    /// `repeat` re-encodes the same prepared plan without clearing between
    /// repeats. The returned duration is CPU prepare/encode/submit time.
    pub(in crate::render) fn draw_with_timestamps_repeat(
        &mut self,
        request: LineRenderRequest<'_>,
        query_set: &wgpu::QuerySet,
        repeat: u32,
    ) -> Result<Duration, RenderError> {
        let started = Instant::now();
        let target = LineTargetInfo {
            width: self.width,
            height: self.height,
            sample_count: self.info.sample_count,
        };
        let prepare_started = Instant::now();
        let plan = self.line.prepare_frame(
            &self.device,
            &self.queue,
            target,
            std::slice::from_ref(&request),
        )?;
        let pack = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX line stamped encoder"),
            });
        encoder.write_timestamp(query_set, 0);
        {
            let (view, resolve) = match self.multisampled.as_ref() {
                Some(multisampled) => (multisampled, Some(&self.resolved_view)),
                None => (&self.resolved_view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GX line stamped render pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            for _ in 0..repeat {
                self.line.encode(&mut pass, &plan)?;
            }
        }
        encoder.write_timestamp(query_set, 1);
        let submit_started = Instant::now();
        let submission = self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        self.last_draw_submission = Some(submission);
        self.last_draw_cpu = Some(DrawCpuStages {
            pack,
            write: Duration::ZERO,
            submit,
        });
        Ok(started.elapsed())
    }
}

fn map_poll_error(error: wgpu::PollError) -> RenderError {
    RenderError::Poll(error.to_string())
}

fn ensure_wait_finished(status: wgpu::PollStatus) -> Result<(), RenderError> {
    if status.wait_finished() {
        Ok(())
    } else {
        Err(RenderError::Poll(format!(
            "submission completed without WaitSucceeded/QueueEmpty: {status:?}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::{ensure_wait_finished, map_poll_error};
    use crate::render::RenderError;

    #[test]
    fn completion_accepts_only_finished_wait_statuses() {
        assert!(ensure_wait_finished(wgpu::PollStatus::QueueEmpty).is_ok());
        assert!(ensure_wait_finished(wgpu::PollStatus::WaitSucceeded).is_ok());
        assert!(matches!(
            ensure_wait_finished(wgpu::PollStatus::Poll),
            Err(RenderError::Poll(_))
        ));
    }

    #[test]
    fn poll_timeout_is_a_typed_rendering_error() {
        assert!(matches!(
            map_poll_error(wgpu::PollError::Timeout),
            RenderError::Poll(_)
        ));
    }
}
