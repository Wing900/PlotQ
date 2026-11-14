//! Ordered MSAA depth route for window frames (experimental).
//!
//! [`SurfaceRenderer::draw_frame_depth`] prepares one frame through the
//! alpha-enabled prepare entry, encodes the depth route's own color/depth pass
//! into its encoded resolve target, bridges that target to the acquired
//! swapchain image and presents once. The ordinary window pass and its MSAA
//! resolve stay untouched.
//!
//! [`SurfaceRenderer::draw_frame_transparent`] is the strategy entry and exists
//! only when `experimental-composite` is enabled, because that build owns both
//! routes. `Auto` decides before prepare changes any resident resource and
//! reports the rejection reason through
//! [`crate::render::depth::TransparentFrameResult::fallback`].
//!
//! A skipped frame (suspended, outdated, occluded) submits nothing and returns
//! no report. A failed depth frame aborts its compute marks; a submitted frame
//! commits them and publishes the report. No CPU readback happens on this path.

use crate::draw::frame::FrameSlot;
use crate::render::depth::{
    DepthFrameReport, DepthPresent, DepthRoute, DepthUnsupported, TransparentStrategy, check_slots,
    check_support, encoded_clear,
};
#[cfg(feature = "experimental-composite")]
use crate::render::depth::{TransparentFrameResult, TransparentRoute};
use crate::render::line::{CurveRenderRequest, LineInstancing, LineRenderRequest, LineTargetInfo};
use crate::render::{PresentOutcome, RenderError, SurfaceRenderer};

impl SurfaceRenderer<'_> {
    /// Select the route used by [`Self::draw_frame_transparent`].
    ///
    /// The default is [`TransparentStrategy::Composite`], so every existing
    /// window caller keeps the historical behaviour without changes.
    pub fn set_transparent_strategy(&mut self, strategy: TransparentStrategy) {
        self.transparent_strategy = strategy;
    }

    /// Route [`Self::draw_frame_transparent`] currently honors.
    pub fn transparent_strategy(&self) -> TransparentStrategy {
        self.transparent_strategy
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
        self.draw_depth_inner(lines, paths, slots)
    }

    /// Report of the most recent submitted depth frame.
    pub fn last_depth_report(&self) -> Option<DepthFrameReport> {
        self.last_depth_report.clone()
    }

    /// Draw one translucent frame using the renderer's current strategy.
    ///
    /// `layers` is the composite route's per-slot paint list. The depth route
    /// draws request style, so a non-empty list forces the composite route;
    /// `Auto` records that reason in `fallback`.
    ///
    /// The result is `None` when the frame was skipped before submission.
    ///
    /// This entry is compiled only with `experimental-composite`; a depth-only
    /// build calls [`Self::draw_frame_depth`].
    #[cfg(feature = "experimental-composite")]
    pub fn draw_frame_transparent(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[crate::render::composite::LayerPaint],
    ) -> Result<(PresentOutcome, Option<TransparentFrameResult>), RenderError> {
        self.last_depth_report = None;
        let mut rejection = self.depth_capability(lines, paths, slots).err();
        if rejection.is_none() {
            rejection = crate::render::depth::check_layer_overrides(layers.len()).err();
        }
        match self.transparent_strategy {
            TransparentStrategy::Composite => {
                let outcome = self.draw_frame_composite(lines, paths, slots, layers)?;
                Ok((outcome, self.composite_result(outcome, None)))
            }
            TransparentStrategy::OrderedMsaa => match rejection {
                Some(reason) => Err(RenderError::DepthUnsupported(reason)),
                None => {
                    let (outcome, report) = self.draw_depth_inner(lines, paths, slots)?;
                    Ok((outcome, report.map(depth_result)))
                }
            },
            TransparentStrategy::Auto => match rejection {
                Some(reason) => {
                    let outcome = self.draw_frame_composite(lines, paths, slots, layers)?;
                    Ok((outcome, self.composite_result(outcome, Some(reason))))
                }
                None => {
                    let (outcome, report) = self.draw_depth_inner(lines, paths, slots)?;
                    Ok((outcome, report.map(depth_result)))
                }
            },
        }
    }

    /// Composite-route result, or `None` when that frame was skipped.
    #[cfg(feature = "experimental-composite")]
    fn composite_result(
        &self,
        outcome: PresentOutcome,
        fallback: Option<DepthUnsupported>,
    ) -> Option<TransparentFrameResult> {
        if outcome == PresentOutcome::Skipped {
            // A skipped frame never reached the composite executor, so the
            // previous report does not describe this call.
            return None;
        }
        self.last_composite_report()
            .map(|report| TransparentFrameResult {
                route: TransparentRoute::Composite,
                fallback,
                depth_report: None,
                composite_report: Some(report),
            })
    }

    fn draw_depth_inner(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<(PresentOutcome, Option<DepthFrameReport>), RenderError> {
        self.last_depth_report = None;
        if self.suspended {
            return Ok((PresentOutcome::Skipped, None));
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        check_support(self.samples, self.background_srgb8, lines, paths)
            .map_err(RenderError::DepthUnsupported)?;
        check_slots(lines, paths, slots).map_err(RenderError::DepthUnsupported)?;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.reconfigure = true;
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.reconfigure = true;
                return Ok((PresentOutcome::Skipped, None));
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok((PresentOutcome::Skipped, None));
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
        let plan = self.line.prepare_frame_experimental(
            &self.device,
            &self.queue,
            target,
            lines,
            paths,
            slots,
        )?;
        self.last_line_stats = Some(plan.stats());
        self.last_depth_report = None;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX depth window encoder"),
            });
        let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
        let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
        let mut report = route.encode(
            &mut self.line,
            &mut encoder,
            &plan,
            encoded_clear(self.background_srgb8),
        )?;
        report.compute_calls = compute
            .curve_compute_calls
            .saturating_add(compute.dash_compute_calls);
        report.present_passes = 1;
        let bridge = self
            .present_bridge
            .as_ref()
            .ok_or(RenderError::InvalidSize)?;
        if let Err(error) = bridge.encode(&mut encoder, &view) {
            self.line.abort_compute_validated(&plan);
            return Err(error);
        }
        self.queue.submit([encoder.finish()]);
        self.line.commit_submission_validated(&self.queue, &plan);
        self.queue.present(frame);
        self.last_depth_report = Some(report.clone());
        // The ordinary frame statistics describe the sRGB target this entry
        // never encoded.
        self.last_frame_stats = None;
        Ok((PresentOutcome::Submitted, Some(report)))
    }
}

/// Build the depth-route result for one submitted frame.
#[cfg(feature = "experimental-composite")]
fn depth_result(report: DepthFrameReport) -> TransparentFrameResult {
    TransparentFrameResult {
        route: TransparentRoute::OrderedMsaa,
        fallback: None,
        depth_report: Some(report),
        composite_report: None,
    }
}
