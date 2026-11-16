use std::time::{Duration, Instant};

use crate::draw::frame::FrameSlot;
use crate::model::{LineId, PathId};
use crate::render::backends::upload_recovery;
use crate::render::{
    DrawCpuStages, OffscreenRenderer, RenderError,
    primitives::stroke::{
        CurveRenderRequest, CurveStatus, LineEncodeStats, LineFrameStats, LineRenderRequest,
        LineTargetInfo,
    },
};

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
        crate::render::core::diagnostics::completion::wait_for_completion(
            &self.device,
            Some(submission),
            timeout,
        )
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

    /// Number of paths with resident GPU state; no readback is performed.
    pub fn resident_path_count(&self) -> usize {
        self.line.resident_path_count()
    }

    /// Draw zero or more GPU lines into one frame.
    ///
    /// All lines share one render pass, one clear and the same MSAA target.
    /// The pass is cleared once before any line draw, so previously encoded
    /// lines in this frame remain visible.
    pub fn draw_frame(&mut self, requests: &[LineRenderRequest<'_>]) -> Result<(), RenderError> {
        self.draw_with_requests(requests, &[], None)
    }

    /// Draw one GPU curve path into the retained offscreen target.
    ///
    /// The path route prepares/uploads control records, encodes the GPU
    /// flattening passes and reuses the line render pipelines. No readback or
    /// completion wait occurs on this path.
    pub fn draw_path(&mut self, request: CurveRenderRequest<'_>) -> Result<(), RenderError> {
        self.draw_with_requests(&[], std::slice::from_ref(&request), None)
    }

    /// Draw zero or more GPU curve paths into the retained offscreen target.
    pub fn draw_paths(&mut self, requests: &[CurveRenderRequest<'_>]) -> Result<(), RenderError> {
        self.draw_with_requests(&[], requests, None)
    }

    /// Draw lines and curve paths into one frame with a single clear.
    pub fn draw_frame_with_paths(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
    ) -> Result<(), RenderError> {
        self.draw_with_requests(lines, paths, None)
    }

    /// Draw lines and paths in an explicit unified slot order with per-slot clip.
    ///
    /// `slots` must follow `draw::frame::FrameSlot` rules: one element per
    /// request, dense unique slot ids, explicit targets and finite zorders. The
    /// frame uses one pass, one clear and one resolve; an empty clip skips only
    /// that slot's draws.
    pub fn draw_frame_ordered(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<(), RenderError> {
        self.draw_with_requests(lines, paths, Some(slots))
    }

    /// Copy the last curve expansion status out of GPU memory.
    ///
    /// Diagnostic only: it submits and waits, so it must stay outside any
    /// measured frame endpoint. `Ok(None)` means the path has no resident GPU
    /// state.
    pub fn read_path_status(&self, id: PathId) -> Result<Option<CurveStatus>, RenderError> {
        Ok(self.line.read_path_status(&self.device, &self.queue, id)?)
    }

    /// Copy the expanded polyline of one path out of GPU memory.
    ///
    /// Diagnostic only: it submits a copy and waits, so it must stay outside
    /// any measured frame endpoint. Points are anchor-local and in command
    /// order; `Ok(None)` means the path has no resident GPU state.
    pub fn read_path_points(&self, id: PathId) -> Result<Option<Vec<[f32; 2]>>, RenderError> {
        Ok(self.line.read_path_points(&self.device, &self.queue, id)?)
    }

    fn draw_with_requests(
        &mut self,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: Option<&[FrameSlot]>,
    ) -> Result<(), RenderError> {
        let target = LineTargetInfo {
            width: self.width,
            height: self.height,
            sample_count: self.info.sample_count,
        };
        let prepare_started = Instant::now();
        let plan = match slots {
            Some(slots) => self.line.prepare_frame_unified(
                &self.device,
                &self.queue,
                target,
                requests,
                paths,
                slots,
            )?,
            None => self.line.prepare_frame_with_paths(
                &self.device,
                &self.queue,
                target,
                requests,
                paths,
            )?,
        };
        let pack = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX line render encoder"),
            });
        // `encode_compute_tracked` flushes this frame's uploads into the
        // buffers that were current when each write was recorded. Growth
        // copies must follow, so every replaced buffer's contents reach the
        // live buffer before the draws read it.
        let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
        // The upload flush inside `encode_compute_tracked` is what encodes the
        // `copy_buffer_to_buffer` commands, so the prepare-time count is stale.
        let copy_commands = self.line.upload_copy_count();
        if let Some(stats) = self.last_line_stats.as_mut() {
            stats.copy_commands = copy_commands;
        }
        let encoded = {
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
            self.line.encode_tracked(&mut pass, &plan)?
        };
        let mut prepared = plan.stats();
        prepared.copy_commands = copy_commands;
        self.last_frame_stats = Some(LineFrameStats {
            prepared,
            compute,
            encoded,
        });
        let submit_started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        let submission = self.queue.submit([encoder.finish()]);
        self.line.commit_submission_validated(&self.queue, &plan);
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
        let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
        let copy_commands = self.line.upload_copy_count();
        if let Some(stats) = self.last_line_stats.as_mut() {
            stats.copy_commands = copy_commands;
        }
        let mut encoded = LineEncodeStats::default();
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
                let pass_stats = self.line.encode_tracked(&mut pass, &plan)?;
                encoded.add(&pass_stats);
            }
        }
        let mut prepared = plan.stats();
        prepared.copy_commands = copy_commands;
        self.last_frame_stats = Some(LineFrameStats {
            prepared,
            compute,
            encoded,
        });
        encoder.write_timestamp(query_set, 1);
        let submit_started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        let submission = self.queue.submit([encoder.finish()]);
        self.line.commit_submission_validated(&self.queue, &plan);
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

#[cfg(test)]
mod tests;
