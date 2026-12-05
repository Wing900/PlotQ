//! Ordered MSAA depth route for translucent offscreen frames (experimental).
//!
//! [`OffscreenRenderer::draw_frame_depth`] is the forced entry: it checks the
//! frame against the depth route's support matrix, prepares the frame through
//! the alpha-enabled prepare entry, encodes the route's own color/depth pass
//! into the route's encoded resolve target and submits once. The ordinary
//! `draw_frame_ordered` path keeps drawing into the sRGB resolved target and is
//! unchanged.
//!
//! A failed frame aborts the compute marks it encoded and never publishes a
//! report; a submitted frame commits the compute and publishes the report.
//! Nothing here maps a buffer or waits for the GPU.

use crate::render::core::clock::{Duration, Instant};

use crate::draw::frame::FrameSlot;
use crate::render::backends::offscreen::depth::{
    DepthFrameReport, DepthRoute, DepthUnsupported, check_slots, check_support, encoded_clear,
};
use crate::render::backends::upload_recovery;
use crate::render::core::memory::upload::UploadTraceEntry;
use crate::render::primitives::stroke::{
    CurveRenderRequest, LineFramePlan, LineInstancing, LineRenderRequest, LineTargetInfo,
};
#[cfg(feature = "gpu-text")]
use crate::render::primitives::text::{PreparedTextBatch, TextBatchTransaction, TextOverlay};
use crate::render::{DrawCpuStages, OffscreenRenderer, RenderError, RenderImage};

/// One prepared depth frame, waiting for its encode and its single submit.
///
/// It borrows nothing from the renderer: the plan owns its frame resources and
/// the renderer owns the plan's commit bookkeeping, which is why the commit
/// entry takes this value back.
struct PreparedDepthFrame {
    plan: LineFramePlan,
    pack: Duration,
}

impl OffscreenRenderer {
    /// Select the instanced short-line fast path for the depth route.
    ///
    /// The default is [`LineInstancing::Off`], so an existing caller keeps the
    /// per-artist encoder. The switch is snapshotted into each plan.
    pub fn set_instancing(&mut self, instancing: LineInstancing) {
        self.line.set_instancing(instancing);
    }

    /// Instancing switch the depth route currently prepares frames with.
    pub fn instancing(&self) -> LineInstancing {
        self.line.instancing()
    }

    /// Select merged point uploads for the shared arena.
    ///
    /// Off by default. The switch is renderer state, so it applies to every
    /// later frame and never reinterprets a prepared plan.
    pub fn set_merge_points(&mut self, merge: bool) {
        self.line.set_merge_points(merge);
    }

    /// Whether merged point uploads are enabled.
    pub fn merge_points(&self) -> bool {
        self.line.merge_points()
    }

    /// Select whether per-artist uniform writes an instanced batch replaces
    /// are dropped before the frame is flushed.
    ///
    /// Off by default, which keeps the historical one-write-per-line path. On
    /// is the U1 mechanism: a slot the depth route draws through a batch reads
    /// its values from the descriptor, so its uniform write is not consumed.
    pub fn set_skip_legacy_uniforms(&mut self, skip: bool) {
        self.line.set_skip_legacy_uniforms(skip);
    }

    /// Whether per-artist uniform writes are dropped for instanced slots.
    pub fn skip_legacy_uniforms(&self) -> bool {
        self.line.skip_legacy_uniforms()
    }

    /// Select whether the fused batch loop owns the short-line support range.
    ///
    /// On by default. The experiment turns it off to measure the per-line path
    /// with the same arena and instancing switches.
    pub fn set_fuse_batch(&mut self, fuse: bool) {
        self.line.set_fuse_batch(fuse);
    }

    /// Whether the fused batch loop owns the short-line support range.
    pub fn fuse_batch(&self) -> bool {
        self.line.fuse_batch()
    }

    /// Check one frame against the depth route's support matrix.
    ///
    /// This runs no prepare, creates no resource and changes no state, so
    /// callers may use it to choose a route before a frame. `slots` must hold
    /// exactly one entry per line and path; other structural slot rules stay
    /// with the frame planner. A `sample_count != 4` renderer, a background
    /// alpha other than 255, a dash request, more than 65536 artists or a slot
    /// count mismatch are reported as [`DepthUnsupported`].
    pub fn depth_capability(
        &self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<(), DepthUnsupported> {
        check_support(self.info.sample_count, self.background_srgb8, lines, paths)?;
        check_slots(lines, paths, slots)
    }

    /// Draw one frame through the ordered MSAA depth route.
    ///
    /// The route reuses this renderer's device, queue and line renderer, so
    /// resident points, runs, curve results and bind groups are shared. The
    /// frame owns its color MSAA, depth and single-sample resolve attachments;
    /// the ordinary sRGB resolved target is not touched, so
    /// [`Self::last_frame_stats`] is cleared after a depth frame.
    ///
    /// # Errors
    ///
    /// [`RenderError::DepthUnsupported`] when the frame is outside the route,
    /// [`RenderError::Line`] for prepare/compute/stage failures and
    /// [`RenderError::InvalidSize`] / [`RenderError::DeviceRequest`] when the
    /// route's attachments or pipelines cannot be created.
    pub fn draw_frame_depth(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<DepthFrameReport, RenderError> {
        self.last_depth_report = None;
        self.depth_capability(lines, paths, slots)
            .map_err(RenderError::DepthUnsupported)?;
        let background = self.background_srgb8;
        self.encode_depth_frame(lines, paths, slots, background)
    }

    /// Report of the most recent submitted depth frame.
    ///
    /// A failed depth frame clears the report before encoding, so a stale
    /// report never describes the latest call.
    pub fn last_depth_report(&self) -> Option<DepthFrameReport> {
        self.last_depth_report.clone()
    }

    /// Start recording this frame's upload writes with their sources.
    ///
    /// The recorder copies each write's bytes, so a traced frame is timed
    /// separately from the frames that produce the p50/p95 figure. Nothing is
    /// read back from the GPU.
    pub fn begin_upload_trace(&mut self) {
        self.line.begin_upload_trace();
    }

    /// Stop recording and return the writes of the frame just traced.
    pub fn take_upload_trace(&mut self) -> Option<Vec<UploadTraceEntry>> {
        self.line.take_upload_trace()
    }

    /// Copy the depth route's resolved color target and return its encoded
    /// RGBA8 bytes.
    ///
    /// Diagnostic and verification only: it allocates a staging buffer,
    /// submits the copy and waits up to 10 s for the map. It must stay outside
    /// any measured draw endpoint. The bytes are the stored `Rgba8Unorm`
    /// values, which the depth fragment writes as sRGB-encoded premultiplied
    /// color.
    ///
    /// # Errors
    ///
    /// [`RenderError::NoDepthFrame`] when no depth frame was submitted for the
    /// current attachments, including after a failed frame or a resize, and
    /// [`RenderError::Readback`] / [`RenderError::Poll`] for copy or map
    /// failures.
    pub fn readback_depth(&self) -> Result<RenderImage, RenderError> {
        let route = self.depth.as_ref().ok_or(RenderError::NoDepthFrame)?;
        if self.last_depth_report.is_none() {
            return Err(RenderError::NoDepthFrame);
        }
        route.readback(&self.device, &self.queue)
    }

    /// Copy the depth route's resolved color target and return **straight**
    /// RGBA8 bytes.
    ///
    /// The route stores sRGB-encoded premultiplied bytes. This entry is the one
    /// boundary that divides the encoded channels by alpha, so an export or a
    /// comparison never has to demultiply a second time. A zero-alpha pixel
    /// becomes `(0, 0, 0, 0)`.
    ///
    /// Diagnostic and verification only, exactly like [`Self::readback_depth`]:
    /// it allocates a staging buffer, submits the copy and waits up to 10 s for
    /// the map, so it must stay outside any measured draw endpoint.
    ///
    /// # Errors
    ///
    /// [`RenderError::NoDepthFrame`] when no depth frame was submitted for the
    /// current attachments, plus the copy/map errors of
    /// [`Self::readback_depth`].
    pub fn readback_depth_straight(&self) -> Result<RenderImage, RenderError> {
        let route = self.depth.as_ref().ok_or(RenderError::NoDepthFrame)?;
        if self.last_depth_report.is_none() {
            return Err(RenderError::NoDepthFrame);
        }
        route.readback_straight(&self.device, &self.queue)
    }

    /// Prepare, encode and submit one depth frame. Support checks already ran.
    fn encode_depth_frame(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        background: [u8; 4],
    ) -> Result<DepthFrameReport, RenderError> {
        let prepared = self.prepare_depth_frame(lines, paths, slots)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ depth offscreen encoder"),
            });
        // The encode helper returned the error without aborting: the Frame
        // Coordinator owns the abort, so clear the flag and the report slot
        // here and drop the transaction as one unit.
        let mut report = match self.encode_depth_into(&mut encoder, &prepared, background) {
            Ok(report) => report,
            Err(error) => {
                self.abort_depth_frame(prepared);
                return Err(error);
            }
        };
        let submit_started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        let submission = self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        let pack = prepared.pack;
        self.commit_depth_frame(prepared, &mut report);
        self.last_draw_submission = Some(submission);
        self.last_draw_cpu = Some(DrawCpuStages {
            pack,
            write: Duration::ZERO,
            submit,
        });
        Ok(report)
    }

    /// Prepare one depth frame without encoding or submitting it.
    ///
    /// Support checks must already have run. The returned plan owns this
    /// frame's prepared resources; pass it to [`Self::encode_depth_into`] and
    /// then to [`Self::commit_depth_frame`], or drop it after
    /// [`Self::abort_depth_frame`].
    ///
    /// # Errors
    ///
    /// [`RenderError::Line`] for prepare failures and
    /// [`RenderError::InvalidSize`] when the route's attachments cannot be
    /// created.
    fn prepare_depth_frame(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<PreparedDepthFrame, RenderError> {
        self.last_depth_report = None;
        self.depth_frame_encoded = false;
        if self.depth.is_none() {
            let route = DepthRoute::new(&self.device, &mut self.line, self.width, self.height)?;
            self.depth = Some(route);
        }
        let target = LineTargetInfo {
            width: self.width,
            height: self.height,
            sample_count: 4,
        };
        let prepare_started = Instant::now();
        let plan = self.line.prepare_frame_depth(
            &self.device,
            &self.queue,
            target,
            lines,
            paths,
            slots,
        )?;
        let pack = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());
        self.last_prepare_probe = Some(plan.prepare_probe());
        // Prepare installs the renderer's dash pipelines on the first dash
        // request, so the depth variant is built here, after prepare and
        // before the pass that draws it.
        if plan.has_dash() {
            let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
            route.ensure_dash_stage(&self.device, &self.line)?;
        }
        Ok(PreparedDepthFrame { plan, pack })
    }

    /// Encode the prepared depth plan into the caller's encoder.
    ///
    /// This records the frame's compute work and its color/depth pass into
    /// `encoder` and submits nothing. It also aborts nothing on error: the
    /// Frame Coordinator owns the abort, so an error is returned to the caller
    /// that holds the transaction. On success the frame is *encoded*: the text
    /// pass may now draw into the same resolve target through
    /// [`Self::encode_text_overlay_into_depth`], and the caller owns the single
    /// submit followed by [`Self::commit_depth_frame`].
    ///
    /// # Errors
    ///
    /// [`RenderError::Line`] when the compute encode or the color pass fails;
    /// the caller must abort with [`Self::abort_depth_frame`].
    fn encode_depth_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        prepared: &PreparedDepthFrame,
        background: [u8; 4],
    ) -> Result<DepthFrameReport, RenderError> {
        let compute = self.line.encode_compute_tracked(encoder, &prepared.plan)?;
        let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
        let mut report = route.encode(
            &mut self.line,
            encoder,
            &prepared.plan,
            encoded_clear(background),
        )?;
        report.compute_calls = compute
            .curve_compute_calls
            .saturating_add(compute.dash_compute_calls);
        report.submits = 0;
        self.depth_frame_encoded = true;
        Ok(report)
    }

    /// Record a submitted depth frame and publish its report.
    ///
    /// Call this after the single submit that carried the encoded frame. It
    /// confirms the plan's uploads and instances, registers the arena
    /// retirement, stamps the real submit count into the report and clears the
    /// encoded flag.
    fn commit_depth_frame(&mut self, prepared: PreparedDepthFrame, report: &mut DepthFrameReport) {
        self.line
            .commit_submission_validated(&self.queue, &prepared.plan);
        self.depth_frame_encoded = false;
        report.submits = 1;
        self.last_depth_report = Some(report.clone());
        // The ordinary frame statistics describe the sRGB target this entry
        // never encoded.
        self.last_frame_stats = None;
    }

    /// Drop an encoded but unsubmitted depth frame.
    ///
    /// Aborts the plan's compute marks and clears the encoded flag, so no
    /// pending or resident stamp publishes and no later text pass can draw
    /// into an abandoned frame.
    fn abort_depth_frame(&mut self, prepared: PreparedDepthFrame) {
        self.line.abort_compute_validated(&prepared.plan);
        self.depth_frame_encoded = false;
        self.last_depth_report = None;
    }

    /// Draw one frame through the ordered MSAA depth route with a text overlay
    /// on the same command buffer.
    ///
    /// This is the single-submit frame coordinator. It runs one transaction:
    ///
    /// 1. `prepare_depth_frame` prepares strokes, curves and dashes.
    /// 2. `encode_depth_into` records the compute work and the color pass into
    ///    one encoder.
    /// 3. `encode_text_overlay_into_depth` records the text pass into the same
    ///    encoder, after the MSAA resolve.
    /// 4. one `queue.submit`.
    /// 5. `commit_depth_frame` commits the plan and publishes the report.
    ///
    /// A failure at any step aborts the plan and publishes no report, so a
    /// caller never sees a partially committed frame. `overlay` must have been
    /// prepared by [`Self::prepare_depth_text`] against this renderer's depth
    /// text resources.
    ///
    /// # Errors
    ///
    /// [`RenderError::DepthUnsupported`] when the frame is outside the route,
    /// plus every error of the prepare, compute, color, text or submit step.
    ///
    /// # Feature gate
    ///
    /// Compiled only with `gpu-text`, because the overlay type and the text
    /// pass it drives live behind that feature. A build with `experimental-depth`
    /// and no `gpu-text` uses [`Self::draw_frame_depth`], which runs the same
    /// transaction with no text pass.
    #[cfg(feature = "gpu-text")]
    pub fn draw_frame_depth_with_text(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        overlay: &mut TextOverlay,
    ) -> Result<DepthFrameReport, RenderError> {
        self.depth_capability(lines, paths, slots)
            .map_err(RenderError::DepthUnsupported)?;
        let background = self.background_srgb8;
        let prepared = self.prepare_depth_frame(lines, paths, slots)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ depth frame coordinator encoder"),
            });
        let mut report = match self.encode_depth_into(&mut encoder, &prepared, background) {
            Ok(report) => report,
            Err(error) => {
                self.abort_depth_frame(prepared);
                return Err(error);
            }
        };
        if let Err(error) = self.encode_text_overlay_into_depth(overlay, &mut encoder) {
            self.abort_depth_frame(prepared);
            return Err(error);
        }
        let pack = prepared.pack;
        let submit_started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        let submission = self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        self.commit_depth_frame(prepared, &mut report);
        self.last_draw_submission = Some(submission);
        self.last_draw_cpu = Some(DrawCpuStages {
            pack,
            write: Duration::ZERO,
            submit,
        });
        Ok(report)
    }

    /// Draw ordered geometry and text, preferring Resident on the resolved target.
    /// Returns the frame report and a Resident receipt when Resident was selected.
    /// The prepared-batch entry remains an explicit T3 route.
    #[cfg(feature = "gpu-text")]
    pub fn draw_frame_depth_with_text_request(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        request: crate::render::primitives::text::TextBatchRequest,
        service: &mut crate::text::TextService,
    ) -> Result<
        (
            DepthFrameReport,
            Option<crate::render::primitives::text::resident::ResidentFrameReceipt>,
        ),
        RenderError,
    > {
        self.depth_capability(lines, paths, slots)
            .map_err(RenderError::DepthUnsupported)?;
        let prepared = self.prepare_depth_frame(lines, paths, slots)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ ordered offscreen text encoder"),
            });
        let mut report =
            match self.encode_depth_into(&mut encoder, &prepared, self.background_srgb8) {
                Ok(report) => report,
                Err(error) => {
                    self.abort_depth_frame(prepared);
                    return Err(error);
                }
            };
        let encoded = (|| -> Result<bool, RenderError> {
            let view = self
                .depth
                .as_ref()
                .ok_or(RenderError::NoDepthFrame)?
                .resolved_view();
            if crate::render::backends::ordered_text::encode(
                &mut self.depth_resident_text,
                &self.device,
                &self.queue,
                view,
                &mut encoder,
                (self.width, self.height),
                &request,
                service,
            )? {
                return Ok(true);
            }
            self.init_depth_text()?;
            let mut batch = self.prepare_depth_text_batch(service, request)?;
            self.encode_depth_text_batch_into(&mut batch, &mut encoder)?;
            batch.commit_after_encode()?;
            Ok(false)
        })();
        let resident = match encoded {
            Ok(resident) => resident,
            Err(error) => {
                self.abort_depth_frame(prepared);
                return Err(error);
            }
        };
        let pack = prepared.pack;
        let submit_started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        let submission = self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        let receipt = if resident {
            self.depth_resident_text.as_mut().map(|overlay| {
                crate::render::backends::resident_overlay::finish(overlay, &self.queue)
            })
        } else {
            None
        };
        self.commit_depth_frame(prepared, &mut report);
        self.last_draw_submission = Some(submission);
        self.last_draw_cpu = Some(DrawCpuStages {
            pack,
            write: Duration::ZERO,
            submit,
        });
        Ok((report, receipt))
    }

    /// Draw one ordered depth frame with an identified C06 text transaction.
    ///
    /// The transaction must come from [`Self::prepare_depth_text_batch`].
    /// Stroke and text encode into one command buffer; text publication occurs
    /// only after its encode succeeds, then the frame submits once.
    #[cfg(feature = "gpu-text")]
    pub fn draw_frame_depth_with_text_batch(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        mut text: TextBatchTransaction,
    ) -> Result<(DepthFrameReport, PreparedTextBatch), RenderError> {
        self.depth_capability(lines, paths, slots)
            .map_err(RenderError::DepthUnsupported)?;
        let background = self.background_srgb8;
        let prepared = self.prepare_depth_frame(lines, paths, slots)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ depth chart frame encoder"),
            });
        let mut report = match self.encode_depth_into(&mut encoder, &prepared, background) {
            Ok(report) => report,
            Err(error) => {
                self.abort_depth_frame(prepared);
                return Err(error);
            }
        };
        if let Err(error) = self.encode_depth_text_batch_into(&mut text, &mut encoder) {
            self.abort_depth_frame(prepared);
            return Err(error);
        }
        let text_meta = match text.commit_after_encode() {
            Ok(meta) => meta,
            Err(error) => {
                self.abort_depth_frame(prepared);
                return Err(error.into());
            }
        };
        let pack = prepared.pack;
        let submit_started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        let submission = self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        self.commit_depth_frame(prepared, &mut report);
        self.last_draw_submission = Some(submission);
        self.last_draw_cpu = Some(DrawCpuStages {
            pack,
            write: Duration::ZERO,
            submit,
        });
        Ok((report, text_meta))
    }
}
