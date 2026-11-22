//! Ordered MSAA depth route for window frames (experimental).
//!
//! [`SurfaceRenderer::draw_frame_depth`] prepares one frame through the
//! alpha-enabled prepare entry, encodes the depth route's own color/depth pass
//! into its encoded resolve target, bridges that target to the acquired
//! swapchain image and presents once. The ordinary window pass and its MSAA
//! resolve stay untouched.
//!
//! A skipped frame (suspended, outdated, occluded) submits nothing and returns
//! no report. A failed depth frame aborts its compute marks; a submitted frame
//! commits them and publishes the report. No CPU readback happens on this path.

use super::OrderedSurfaceTiming;
use crate::draw::frame::FrameSlot;
use crate::render::backends::offscreen::depth::{
    DepthFrameReport, DepthPresent, DepthRoute, DepthUnsupported, check_slots, check_support,
    encoded_clear,
};
use crate::render::primitives::stroke::{
    CurveRenderRequest, LineInstancing, LineRenderRequest, LineTargetInfo,
};
use crate::render::{PresentOutcome, RenderError, SurfaceRenderer};
use std::time::Instant;

#[cfg(feature = "gpu-text")]
use crate::render::primitives::text::resident::{
    AtlasError, EncodeError, OverlayError, OverlayLabel, ResidentText,
};
#[cfg(feature = "gpu-text")]
use crate::render::primitives::text::rotation::{QuarterTurn, quarter_turn};
#[cfg(feature = "gpu-text")]
use crate::render::primitives::text::{
    TextBatchRequest, TextBatchTransaction, TextRenderError, clip_to_bounds,
};
#[cfg(feature = "gpu-text")]
use crate::text::TextService;

#[cfg(feature = "gpu-text")]
enum OrderedText<'a> {
    Prepared(TextBatchTransaction),
    Auto(TextBatchRequest, &'a mut TextService),
}

impl SurfaceRenderer<'_> {
    /// CPU phase timings of the last successfully submitted ordered stroke frame.
    /// Skipped and failed attempts clear the previous receipt.
    pub fn last_ordered_timing(&self) -> Option<OrderedSurfaceTiming> {
        self.last_ordered_timing
    }

    /// Select the instanced short-line fast path for the depth route.
    ///
    /// The default is [`LineInstancing::Off`], so every existing caller keeps
    /// the per-artist encoder. The switch is snapshotted into each plan.
    pub fn set_instancing(&mut self, instancing: LineInstancing) {
        self.line.set_instancing(instancing);
    }

    /// Instancing switch the depth route currently prepares frames with.
    pub fn instancing(&self) -> LineInstancing {
        self.line.instancing()
    }

    /// Check one frame against the depth route's support matrix.
    ///
    /// Runs no prepare, creates no resource and changes no state. A window
    /// renderer created without MSAA4, a transparent background, a dash request,
    /// more than 65536 artists or a slot count mismatch are reported explicitly.
    pub fn depth_capability(
        &self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<(), DepthUnsupported> {
        check_support(self.samples, self.background_srgb8, lines, paths)?;
        check_slots(lines, paths, slots)
    }

    /// Draw one frame through the ordered MSAA depth route and present it.
    ///
    /// This is the forced route: an unsupported frame returns
    /// [`RenderError::DepthUnsupported`] instead of falling back. The window
    /// keeps its background, format and present mode; only the artist encoding
    /// and one bridge pass differ.
    ///
    /// The returned report is `None` when the frame was skipped because the
    /// surface was suspended, outdated or temporarily unavailable.
    ///
    /// # Errors
    ///
    /// [`RenderError::DepthUnsupported`] for an unsupported frame,
    /// [`RenderError::Line`] for prepare/compute/stage failures,
    /// [`RenderError::Surface`] for acquisition or bridge failures and
    /// [`RenderError::DeviceRequest`] when depth pipelines cannot be created.
    pub fn draw_frame_depth(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<(PresentOutcome, Option<DepthFrameReport>), RenderError> {
        self.draw_depth_inner(
            lines,
            paths,
            slots,
            #[cfg(feature = "gpu-text")]
            None,
        )
    }

    /// Encode ordered strokes and prepared text, then submit and present once.
    #[cfg(feature = "gpu-text")]
    pub fn draw_frame_depth_with_text_batch(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        text: crate::render::primitives::text::TextBatchTransaction,
    ) -> Result<(PresentOutcome, Option<DepthFrameReport>), RenderError> {
        self.draw_depth_inner(lines, paths, slots, Some(OrderedText::Prepared(text)))
    }

    /// Draw ordered geometry and text, preferring Resident for eligible labels.
    /// The prepared-batch entry point remains an explicit T3 control.
    #[cfg(feature = "gpu-text")]
    pub fn draw_frame_depth_with_text_request(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        request: TextBatchRequest,
        service: &mut TextService,
    ) -> Result<(PresentOutcome, Option<DepthFrameReport>), RenderError> {
        self.draw_depth_inner(
            lines,
            paths,
            slots,
            Some(OrderedText::Auto(request, service)),
        )
    }

    #[cfg(feature = "gpu-text")]
    fn prepare_ordered_resident(
        &mut self,
        request: &TextBatchRequest,
        service: &mut TextService,
    ) -> Result<bool, RenderError> {
        const CAPACITY: u32 = 8192;
        if (request.target_width_px, request.target_height_px) != self.window_size() {
            return Ok(false);
        }
        let height = f64::from(request.target_height_px);
        let mut labels = Vec::with_capacity(request.labels.len().min(CAPACITY as usize));
        for label in request.drawable_labels() {
            let left = f64::from(label.placement.left);
            let top = f64::from(label.placement.top);
            if !left.is_finite() || !top.is_finite() {
                return Err(
                    TextRenderError::Prepare("non-finite ordered text placement".into()).into(),
                );
            }
            if left < 0.0
                || left > f64::from(request.target_width_px)
                || label.id.slot >= CAPACITY
                || label.clip.is_some_and(|c| {
                    let b = clip_to_bounds(c, request.target_height_px);
                    c.left_px != f64::from(b.left)
                        || c.left_px + c.width_px != f64::from(b.right)
                        || height - c.top_px != f64::from(b.top)
                        || height - c.top_px + c.height_px != f64::from(b.bottom)
                })
            {
                return Ok(false);
            }
            let turn = if label.rotation_degrees == 0.0 {
                0
            } else {
                match quarter_turn(label.rotation_degrees) {
                    Some(QuarterTurn::One) => 1,
                    Some(QuarterTurn::Two) => 2,
                    Some(QuarterTurn::Three) => 3,
                    None => return Ok(false),
                }
            };
            labels.push(OverlayLabel {
                id: label.id,
                shaped: label.shaped.clone(),
                pen_x: left,
                baseline_y: height - top - label.shaped.metrics.ascent_px,
                color: label.color,
                clip: label.clip,
                painter_rank: labels.len() as u32,
                turn,
            });
        }
        if labels.is_empty() {
            return Ok(false);
        }
        if self.depth_resident_text.is_none() {
            self.depth_resident_text = Some(
                ResidentText::new(
                    &self.device,
                    crate::render::DEPTH_COLOR_FORMAT,
                    request.target_width_px,
                    request.target_height_px,
                    CAPACITY,
                    512,
                    2048,
                    16,
                )
                .map_err(|error| RenderError::DeviceRequest(error.to_string()))?,
            );
        }
        let overlay = self
            .depth_resident_text
            .as_mut()
            .ok_or(TextRenderError::NotInitialized)?;
        if !overlay.has_submission_room() {
            return Ok(false);
        }
        overlay.set_target_size(request.target_width_px, request.target_height_px);
        match overlay.prepare(&self.device, &self.queue, service, &labels) {
            Ok(_) => Ok(true),
            Err(error) => match error {
                OverlayError::Atlas(
                    AtlasError::AllPinned { .. }
                    | AtlasError::GlyphTooLarge { .. }
                    | AtlasError::TooManyInFlight { .. },
                )
                | OverlayError::Encode(EncodeError::ArenaFull { .. }) => Ok(false),
                _ => Err(RenderError::DeviceRequest(error.to_string())),
            },
        }
    }

    /// Report of the most recent submitted depth frame.
    pub fn last_depth_report(&self) -> Option<DepthFrameReport> {
        self.last_depth_report.clone()
    }

    fn draw_depth_inner(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        #[cfg(feature = "gpu-text")] text: Option<OrderedText<'_>>,
    ) -> Result<(PresentOutcome, Option<DepthFrameReport>), RenderError> {
        let started = Instant::now();
        #[cfg(feature = "gpu-text")]
        {
            self.last_resident_receipt = None;
        }
        self.last_ordered_timing = None;
        self.last_depth_report = None;
        self.last_frame_stats = None;
        self.last_line_stats = None;
        if self.suspended {
            return Ok((PresentOutcome::Skipped, None));
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        check_support(self.samples, self.background_srgb8, lines, paths)
            .map_err(RenderError::DepthUnsupported)?;
        check_slots(lines, paths, slots).map_err(RenderError::DepthUnsupported)?;
        let acquire_started = Instant::now();
        let frame = match self.acquire() {
            crate::render::backends::surface::Acquired::Frame(frame) => frame,
            crate::render::backends::surface::Acquired::Skipped => {
                self.skipped_frames += 1;
                return Ok((PresentOutcome::Skipped, None));
            }
            crate::render::backends::surface::Acquired::Failed(error) => return Err(error),
        };
        let acquire = acquire_started.elapsed();
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut rebind = false;
        if self.depth.is_none() {
            let route = DepthRoute::new(
                &self.device,
                &mut self.line,
                self.config.width,
                self.config.height,
            )?;
            self.depth = Some(route);
            rebind = true;
        }
        if self.present_bridge.is_none() {
            self.present_bridge = Some(DepthPresent::new(&self.device, self.config.format)?);
            rebind = true;
        }
        if rebind {
            let route = self.depth.as_ref().ok_or(RenderError::InvalidSize)?;
            let bridge = self
                .present_bridge
                .as_mut()
                .ok_or(RenderError::InvalidSize)?;
            bridge.rebind(&self.device, route.resolved_view());
        }

        let target = LineTargetInfo {
            width: self.config.width,
            height: self.config.height,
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
        let prepare = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());
        self.last_depth_report = None;

        let encode_started = Instant::now();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX depth window encoder"),
            });
        let compute = match self.line.encode_compute_tracked(&mut encoder, &plan) {
            Ok(compute) => compute,
            Err(error) => {
                self.line.abort_compute_validated(&plan);
                return Err(error.into());
            }
        };
        let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
        let mut report = match route.encode(
            &mut self.line,
            &mut encoder,
            &plan,
            encoded_clear(self.background_srgb8),
        ) {
            Ok(report) => report,
            Err(error) => {
                self.line.abort_compute_validated(&plan);
                return Err(error);
            }
        };
        report.compute_calls = compute
            .curve_compute_calls
            .saturating_add(compute.dash_compute_calls);
        report.present_passes = 1;
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        let text_started = Instant::now();
        #[cfg(feature = "gpu-text")]
        let (text, resident) = {
            let resolved = route.resolved_view().clone();
            let encode_text = (|| -> Result<_, RenderError> {
                let mut batch = match text {
                    None => return Ok((None, false)),
                    Some(OrderedText::Prepared(batch)) => batch,
                    Some(OrderedText::Auto(request, service)) => {
                        if self.prepare_ordered_resident(&request, service)? {
                            let overlay = self
                                .depth_resident_text
                                .as_mut()
                                .ok_or(TextRenderError::NotInitialized)?;
                            let flush = Self::encode_resident_overlay(
                                overlay,
                                &self.device,
                                &self.queue,
                                &resolved,
                                &mut encoder,
                                true,
                            );
                            if flush.is_encoded() {
                                return Ok((None, true));
                            }
                            overlay.abort_uploads();
                            if !matches!(
                                flush,
                                crate::render::primitives::text::resident::FlushOutcome::Parked(
                                    crate::render::primitives::text::resident::FlushBlock::NoSlot { .. }
                                )
                            ) {
                                return Err(RenderError::DeviceRequest(format!(
                                    "ordered resident upload failed: {flush:?}"
                                )));
                            }
                        }
                        self.prepare_depth_text_batch(service, request)?
                    }
                };
                let resources = self
                    .depth_text
                    .as_ref()
                    .ok_or(TextRenderError::NotInitialized)?;
                batch.encode_into(resources, &mut encoder, &resolved)?;
                Ok((Some(batch), false))
            })();
            match encode_text {
                Ok(selection) => selection,
                Err(error) => {
                    self.line.abort_compute_validated(&plan);
                    return Err(error);
                }
            }
        };
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        let text_elapsed = text_started.elapsed();
        let bridge_result = self
            .present_bridge
            .as_ref()
            .ok_or(RenderError::InvalidSize)
            .and_then(|bridge| bridge.encode(&mut encoder, &view));
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        let bridge_result =
            bridge_result.and_then(|()| self.capture_for_acceptance(&frame.texture, &mut encoder));
        let capture = match bridge_result {
            Ok(capture) => capture,
            Err(error) => {
                self.line.abort_compute_validated(&plan);
                #[cfg(feature = "gpu-text")]
                if resident {
                    self.depth_resident_text = None;
                }
                return Err(error);
            }
        };
        #[cfg(not(all(feature = "gpu-text", feature = "test-hooks")))]
        let () = capture;
        let commands = encoder.finish();
        let encode = encode_started.elapsed();
        let submit_started = Instant::now();
        crate::render::backends::upload_recovery::submit_upload_recovery(
            &mut self.line,
            &self.device,
            &self.queue,
        );
        self.queue.submit([commands]);
        #[cfg(feature = "gpu-text")]
        if resident {
            self.last_resident_receipt = self
                .depth_resident_text
                .as_mut()
                .map(|overlay| Self::finish_resident_overlay(overlay, &self.queue));
        }
        let submit = submit_started.elapsed();
        #[cfg(feature = "gpu-text")]
        if let Some(transaction) = text {
            transaction.commit_after_encode()?;
        }
        self.line.commit_submission_validated(&self.queue, &plan);
        let present_started = Instant::now();
        self.queue.present(frame);
        let present = present_started.elapsed();
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        if let Some(buffer) = capture {
            self.read_capture_for_acceptance(buffer)?;
        }
        self.last_depth_report = Some(report.clone());
        // The ordinary frame statistics describe the sRGB target this entry
        // never encoded.
        self.last_frame_stats = None;
        self.last_ordered_timing = Some(OrderedSurfaceTiming {
            acquire,
            prepare,
            encode,
            #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
            text: text_elapsed,
            submit,
            present,
            total: started.elapsed(),
        });
        Ok((PresentOutcome::Submitted, Some(report)))
    }
}
