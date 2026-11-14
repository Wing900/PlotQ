use std::time::{Duration, Instant};

use super::super::{
    DrawCpuStages, OffscreenRenderer, RenderError,
    line::{
        CurveRenderRequest, CurveStatus, LineEncodeStats, LineFrameStats, LineRenderRequest,
        LineTargetInfo,
    },
};
use crate::draw::frame::FrameSlot;
use crate::model::{LineId, PathId};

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
    use crate::model::{Line2D, LineData, LineId, LineStyle};
    use crate::render::line::{
        LineAppearance, LineCap, LineDash, LineJoin, LineRenderRequest, LineTargetInfo, LineView,
    };
    use crate::render::{Antialiasing, OffscreenRenderer, RenderError, RendererConfig};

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

    const DASH_TEST_WIDTH: u32 = 160;
    const DASH_TEST_HEIGHT: u32 = 120;

    fn dash_test_renderer() -> Result<OffscreenRenderer, Box<dyn std::error::Error>> {
        Ok(OffscreenRenderer::new(RendererConfig {
            width: DASH_TEST_WIDTH,
            height: DASH_TEST_HEIGHT,
            background_srgb8: [255, 255, 255, 255],
            antialiasing: Antialiasing::Msaa4,
            ..RendererConfig::default()
        })?)
    }

    fn dash_test_line() -> Result<Line2D, Box<dyn std::error::Error>> {
        Ok(Line2D::new(
            LineId::new(1),
            LineData::from_points(vec![[0.0, 5.0], [10.0, 5.0]]),
            LineStyle {
                color: [0.0, 0.0, 0.0, 1.0],
                width_points: 4.0,
                visible: true,
            },
        )?)
    }

    fn dash_test_view() -> Result<LineView, Box<dyn std::error::Error>> {
        Ok(LineView::from_ranges(
            [0.0, 10.0],
            [0.0, 10.0],
            [f64::from(DASH_TEST_WIDTH), f64::from(DASH_TEST_HEIGHT)],
            100.0,
        )?)
    }

    fn dash_test_target() -> LineTargetInfo {
        LineTargetInfo {
            width: DASH_TEST_WIDTH,
            height: DASH_TEST_HEIGHT,
            sample_count: 4,
        }
    }

    fn dash_test_request<'a>(
        line: &'a Line2D,
        dash: LineDash,
    ) -> Result<LineRenderRequest<'a>, Box<dyn std::error::Error>> {
        Ok(LineRenderRequest {
            line,
            view: dash_test_view()?,
            appearance: LineAppearance {
                cap: LineCap::Butt,
                join: LineJoin::Miter,
                miter_limit: 4.0,
            },
            dash: Some(dash),
        })
    }

    fn dash_test_dash(
        pattern: &[f64],
        offset: f64,
        cap: LineCap,
    ) -> Result<LineDash, Box<dyn std::error::Error>> {
        Ok(LineDash::new(pattern, offset, cap, LineJoin::Miter, 4.0)?)
    }

    fn draw_prepared(
        renderer: &mut OffscreenRenderer,
        plan: &crate::render::line::LineFramePlan,
    ) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX dash cache regression encoder"),
            });
        renderer.line.encode_compute(&mut encoder, plan)?;
        {
            let (view, resolve) = match renderer.multisampled.as_ref() {
                Some(multisampled) => (multisampled, Some(&renderer.resolved_view)),
                None => (&renderer.resolved_view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GX dash cache regression pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(renderer.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            renderer.line.encode(&mut pass, plan)?;
        }
        let submission = renderer.queue.submit([encoder.finish()]);
        renderer.last_draw_submission = Some(submission);
        renderer.wait_for_last_draw(std::time::Duration::from_secs(10))?;
        Ok(renderer.readback()?.rgba)
    }

    fn draw_direct(
        renderer: &mut OffscreenRenderer,
        request: LineRenderRequest<'_>,
    ) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        renderer.draw_frame(&[request])?;
        renderer.wait_for_last_draw(std::time::Duration::from_secs(10))?;
        Ok(renderer.readback()?.rgba)
    }

    fn direct_image(line: &Line2D, dash: LineDash) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut renderer = dash_test_renderer()?;
        draw_direct(&mut renderer, dash_test_request(line, dash)?)
    }

    fn image_fingerprint(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    fn assert_image_matches(actual: &[u8], expected: &[u8], label: &str) {
        assert_eq!(
            actual.len(),
            expected.len(),
            "{label}: byte length mismatch"
        );
        let differing = actual
            .iter()
            .zip(expected)
            .filter(|(left, right)| left != right)
            .count();
        assert_eq!(differing, 0, "{label}: images differ in {differing} bytes");
        let (pixels, remainder) = actual.as_chunks::<4>();
        assert!(
            remainder.is_empty(),
            "{label}: RGBA length is not divisible by 4"
        );
        let inked = pixels
            .iter()
            .filter(|pixel| pixel[0] < 240 || pixel[1] < 240 || pixel[2] < 240)
            .count();
        assert!(inked > 0, "{label}: both images are blank");
        println!(
            "{label}: bytes={} diff=0 inked={inked} fnv={:016x}",
            actual.len(),
            image_fingerprint(actual)
        );
    }

    fn prepare(
        renderer: &mut OffscreenRenderer,
        request: LineRenderRequest<'_>,
    ) -> Result<crate::render::line::LineFramePlan, Box<dyn std::error::Error>> {
        Ok(renderer.line.prepare_frame(
            &renderer.device,
            &renderer.queue,
            dash_test_target(),
            &[request],
        )?)
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn dash_two_prepares_before_first_encode_match_direct_draw()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut renderer = dash_test_renderer()?;
        let line = dash_test_line()?;
        let dash = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
        let first = prepare(&mut renderer, dash_test_request(&line, dash)?)?;
        let second = prepare(&mut renderer, dash_test_request(&line, dash)?)?;
        drop(first);
        assert_eq!(second.stats().dash_tessellations, 1);
        assert_eq!(second.stats().dash_scan_points, 2);
        let actual = draw_prepared(&mut renderer, &second)?;
        let expected = direct_image(&line, dash)?;
        assert_image_matches(&actual, &expected, "double-prepare");
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn dash_a_b_a_offset_preserves_resident_draw() -> Result<(), Box<dyn std::error::Error>> {
        let mut renderer = dash_test_renderer()?;
        let line = dash_test_line()?;
        let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
        let b = dash_test_dash(&[2.0, 2.0], 1.5, LineCap::Butt)?;
        let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
        let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
        drop(b_plan);
        let a_again = prepare(&mut renderer, dash_test_request(&line, a)?)?;
        assert_eq!(
            a_again.stats().dash_tessellations,
            0,
            "returning to resident A must not tessellate"
        );
        assert_eq!(a_again.stats().dash_scan_points, 0);
        let actual = draw_prepared(&mut renderer, &a_again)?;
        let expected = direct_image(&line, a)?;
        assert_image_matches(&actual, &expected, "A->B->A offset");
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn dash_a_b_a_pattern_preserves_resident_draw() -> Result<(), Box<dyn std::error::Error>> {
        let mut renderer = dash_test_renderer()?;
        let line = dash_test_line()?;
        let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
        // A longer period has no larger vertex bound, so this exercises a
        // pattern/CPU-state change without forcing vertex growth.
        let b = dash_test_dash(&[4.0, 2.0], 0.0, LineCap::Butt)?;
        let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
        let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
        drop(b_plan);
        let a_again = prepare(&mut renderer, dash_test_request(&line, a)?)?;
        assert_eq!(
            a_again.stats().dash_tessellations,
            0,
            "returning to resident A must not tessellate after pattern B"
        );
        let actual = draw_prepared(&mut renderer, &a_again)?;
        let expected = direct_image(&line, a)?;
        assert_image_matches(&actual, &expected, "A->B->A pattern");
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn dash_a_b_a_cap_growth_match_direct_draw() -> Result<(), Box<dyn std::error::Error>> {
        let mut renderer = dash_test_renderer()?;
        let line = dash_test_line()?;
        let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
        let b = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Round)?;
        let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
        let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
        assert!(
            b_plan.stats().buffer_creations > 0,
            "cap change should grow the vertex buffer"
        );
        drop(b_plan);
        let a_again = prepare(&mut renderer, dash_test_request(&line, a)?)?;
        assert!(
            a_again.stats().dash_tessellations >= 1,
            "growth invalidation requires A tessellation"
        );
        let actual = draw_prepared(&mut renderer, &a_again)?;
        let expected = direct_image(&line, a)?;
        assert_image_matches(&actual, &expected, "A->B->A cap-growth");
        Ok(())
    }

    #[test]
    #[ignore = "requires DX12 hardware; run with --ignored"]
    fn dash_a_b_c_pattern_and_cap_match_direct_draw() -> Result<(), Box<dyn std::error::Error>> {
        let mut renderer = dash_test_renderer()?;
        let line = dash_test_line()?;
        let a = dash_test_dash(&[2.0, 2.0], 0.0, LineCap::Butt)?;
        let b = dash_test_dash(&[3.0, 1.0], 1.0, LineCap::Butt)?;
        let c = dash_test_dash(&[3.0, 1.0], 0.5, LineCap::Round)?;
        let _drawn_a = draw_direct(&mut renderer, dash_test_request(&line, a)?)?;
        let b_plan = prepare(&mut renderer, dash_test_request(&line, b)?)?;
        drop(b_plan);
        let c_plan = prepare(&mut renderer, dash_test_request(&line, c)?)?;
        assert!(c_plan.stats().dash_tessellations >= 1);
        let actual = draw_prepared(&mut renderer, &c_plan)?;
        let expected = direct_image(&line, c)?;
        assert_image_matches(&actual, &expected, "A->B->C");
        Ok(())
    }
}
