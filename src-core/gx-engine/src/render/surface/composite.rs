//! Opt-in transparent window frame with GPU presentation (C04, experimental).
//!
//! [`SurfaceRenderer::draw_frame_composite`] keeps the window contract of the
//! ordinary route: an opaque background, an sRGB swapchain image and one submit
//! per frame. The difference is that translucent artists are composited through
//! the ordered coverage route into the executor's encoded scene, which the
//! presentation adapter samples and writes to the acquired surface view in the
//! same command buffer. The window path never reads pixels back to the CPU.
//!
//! A transparent background is rejected by the presentation contract before
//! anything is encoded; an explicit image is exported from the offscreen entry
//! instead. The default opaque pass in `draw_frame_inner` is unchanged.
//!
//! Presentation is configured from the adapter's actual state: a failed
//! `configure_present` leaves the executor published without an adapter, and
//! the next frame retries. A frame that fails after compute aborts its compute
//! marks, so a retry with the same revisions re-encodes those passes.

use crate::draw::frame::FrameSlot;
use crate::render::composite::{
    Background, ExecutorTarget, FrameReport, LayerPaint, Srgba8, build_plan, coverage_sources,
    ensure_executor, schedule_geometry,
};
use crate::render::line::{CurveRenderRequest, LineRenderRequest, LineTargetInfo};
use crate::render::{PresentOutcome, RenderError, SurfaceRenderer};

impl SurfaceRenderer<'_> {
    /// Draw one experimental transparent window frame and present it.
    ///
    /// `layers` supplies one [`LayerPaint`] per frame slot, in any order. The
    /// prepared frame supplies the order, kind, clip and prepared draw count; a
    /// slot with no resident geometry is planned as `Paint::None` and performs no
    /// pass. The frame is prepared once on the same `LineRenderer`, encoded into
    /// one command buffer and submitted once before `Queue::present`.
    ///
    /// # Errors
    ///
    /// [`RenderError::Line`] for prepare/compute/stage failures,
    /// [`RenderError::Composite`] for plan, coverage, scene, present or
    /// executor failures, and [`RenderError::Surface`] for acquisition
    /// failures. The `PresentError::TransparentBackground` contract is enforced
    /// by `configure_present`, so a transparent background never reaches a
    /// window write.
    pub fn draw_frame_composite(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[LayerPaint],
    ) -> Result<PresentOutcome, RenderError> {
        if self.suspended {
            return Ok(PresentOutcome::Skipped);
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.reconfigure = true;
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.reconfigure = true;
                return Ok(PresentOutcome::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(PresentOutcome::Skipped);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                return Err(RenderError::Surface(
                    "surface lost; recreate the window renderer".into(),
                ));
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(RenderError::Surface(
                    "surface acquisition failed validation".into(),
                ));
            }
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let background = Background {
            color: Srgba8 {
                r: self.background_srgb8[0],
                g: self.background_srgb8[1],
                b: self.background_srgb8[2],
                a: self.background_srgb8[3],
            },
        };
        let target = LineTargetInfo {
            width: self.config.width,
            height: self.config.height,
            sample_count: self.samples,
        };
        self.last_composite_report = None;
        let prepared = self.line.prepare_frame_experimental(
            &self.device,
            &self.queue,
            target,
            lines,
            paths,
            slots,
        )?;
        self.last_line_stats = Some(prepared.stats());

        let plan = build_plan(&prepared, layers, background)?;
        let executor = ensure_executor(
            &mut self.composite,
            &self.device,
            &self.line,
            ExecutorTarget {
                width: self.config.width,
                height: self.config.height,
                sample_count: self.samples,
                background,
            },
            &prepared,
        )?;
        // "Executor exists" is not "present adapter exists": a failed
        // configuration leaves the executor published, so the readiness check
        // must be the adapter's own format.
        if !executor.present_ready(self.config.format) {
            executor.configure_present(&self.device, self.config.format)?;
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX C04 window composite encoder"),
            });
        self.line.encode_compute_tracked(&mut encoder, &prepared)?;
        let stages = match self.line.coverage_stages(executor.coverage_pipelines()) {
            Ok(stages) => stages,
            Err(error) => {
                self.line.abort_compute_validated(&prepared);
                return Err(RenderError::Line(error));
            }
        };
        let sources = coverage_sources(&self.line, &prepared, &stages, plan.entries().len());
        let geometry = match schedule_geometry(&plan, &prepared, &sources, prepared.clip_target()) {
            Ok(geometry) => geometry,
            Err(error) => {
                drop(sources);
                drop(stages);
                self.line.abort_compute_validated(&prepared);
                return Err(RenderError::Composite(error));
            }
        };
        let report = match executor.encode_frame(
            &self.device,
            &self.queue,
            &mut encoder,
            prepared.ordered_slots(),
            &plan,
            &geometry,
        ) {
            Ok(report) => report,
            Err(error) => {
                drop(geometry);
                drop(sources);
                drop(stages);
                self.line.abort_compute_validated(&prepared);
                return Err(RenderError::Composite(error));
            }
        };
        drop(geometry);
        drop(sources);
        drop(stages);
        if let Err(error) = executor.present(&self.device, &mut encoder, &view) {
            self.line.abort_compute_validated(&prepared);
            return Err(RenderError::Composite(error));
        }
        self.queue.submit([encoder.finish()]);
        self.line
            .commit_submission_validated(&self.queue, &prepared);
        executor.mark_submitted();
        self.last_composite_report = Some(report);
        self.last_frame_stats = None;
        self.queue.present(frame);
        Ok(PresentOutcome::Submitted)
    }

    /// Report of the most recent experimental composite frame.
    pub fn last_composite_report(&self) -> Option<FrameReport> {
        self.last_composite_report
    }
}
