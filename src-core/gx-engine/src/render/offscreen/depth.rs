//! Ordered MSAA depth route for translucent offscreen frames (experimental).
//!
//! [`OffscreenRenderer::draw_frame_depth`] is the forced entry: it checks the
//! frame against the depth route's support matrix, prepares the frame through
//! the alpha-enabled prepare entry, encodes the route's own color/depth pass
//! into the route's encoded resolve target and submits once. The ordinary
//! `draw_frame_ordered` path keeps drawing into the sRGB resolved target and is
//! unchanged.
//!
//! [`OffscreenRenderer::draw_frame_transparent`] is the strategy entry. It
//! exists only when `experimental-composite` is enabled, because that build is
//! the one that owns both routes. `Auto` decides before prepare touches any
//! resident resource and reports the rejection reason in
//! [`crate::render::depth::TransparentFrameResult::fallback`].
//!
//! A failed frame aborts the compute marks it encoded and never publishes a
//! report; a submitted frame commits the compute and publishes the report.
//! Nothing here maps a buffer or waits for the GPU.

use std::time::{Duration, Instant};

use crate::draw::frame::FrameSlot;
use crate::render::depth::{
    DepthFrameReport, DepthRoute, DepthUnsupported, TransparentStrategy, check_slots,
    check_support, encoded_clear,
};
#[cfg(feature = "experimental-composite")]
use crate::render::depth::{TransparentFrameResult, TransparentRoute};
use crate::render::line::{CurveRenderRequest, LineInstancing, LineRenderRequest, LineTargetInfo};
use crate::render::{DrawCpuStages, OffscreenRenderer, RenderError, RenderImage, UploadTraceEntry};

impl OffscreenRenderer {
    /// Select the route used by [`Self::draw_frame_transparent`].
    ///
    /// The default is [`TransparentStrategy::Composite`], so an existing caller
    /// that never touches this setting keeps the historical behaviour. The
    /// value is renderer state, not frame state.
    pub fn set_transparent_strategy(&mut self, strategy: TransparentStrategy) {
        self.transparent_strategy = strategy;
    }

    /// Route [`Self::draw_frame_transparent`] currently honors.
    pub fn transparent_strategy(&self) -> TransparentStrategy {
        self.transparent_strategy
    }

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

    /// Draw one translucent frame using the renderer's current strategy.
    ///
    /// `layers` is the composite route's per-slot paint list. The depth route
    /// draws request style, so a non-empty list forces the composite route
    /// instead of silently ignoring an override; `Auto` records that in
    /// `fallback`. The background is the renderer's construction background on
    /// both routes.
    ///
    /// This entry is compiled only with `experimental-composite`; a build with
    /// only `experimental-depth` calls [`Self::draw_frame_depth`].
    ///
    /// # Errors
    ///
    /// [`RenderError::DepthUnsupported`] when the strategy forces the depth
    /// route on an unsupported frame, plus every error of the route that ran.
    #[cfg(feature = "experimental-composite")]
    pub fn draw_frame_transparent(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[crate::render::composite::LayerPaint],
    ) -> Result<TransparentFrameResult, RenderError> {
        self.last_depth_report = None;
        let mut rejection = self.depth_capability(lines, paths, slots).err();
        if rejection.is_none() {
            rejection = crate::render::depth::check_layer_overrides(layers.len()).err();
        }
        match self.transparent_strategy {
            TransparentStrategy::Composite => {
                let report = self.draw_composite_route(lines, paths, slots, layers)?;
                Ok(TransparentFrameResult {
                    route: TransparentRoute::Composite,
                    fallback: None,
                    depth_report: None,
                    composite_report: Some(report),
                })
            }
            TransparentStrategy::OrderedMsaa => match rejection {
                Some(reason) => Err(RenderError::DepthUnsupported(reason)),
                None => {
                    let background = self.background_srgb8;
                    let report = self.encode_depth_frame(lines, paths, slots, background)?;
                    Ok(TransparentFrameResult {
                        route: TransparentRoute::OrderedMsaa,
                        fallback: None,
                        depth_report: Some(report),
                        composite_report: None,
                    })
                }
            },
            TransparentStrategy::Auto => match rejection {
                Some(reason) => {
                    let report = self.draw_composite_route(lines, paths, slots, layers)?;
                    Ok(TransparentFrameResult {
                        route: TransparentRoute::Composite,
                        fallback: Some(reason),
                        depth_report: None,
                        composite_report: Some(report),
                    })
                }
                None => {
                    let background = self.background_srgb8;
                    let report = self.encode_depth_frame(lines, paths, slots, background)?;
                    Ok(TransparentFrameResult {
                        route: TransparentRoute::OrderedMsaa,
                        fallback: None,
                        depth_report: Some(report),
                        composite_report: None,
                    })
                }
            },
        }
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

    /// Prepare, encode and submit one depth frame. Support checks already ran.
    fn encode_depth_frame(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        background: [u8; 4],
    ) -> Result<DepthFrameReport, RenderError> {
        self.last_depth_report = None;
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

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX depth offscreen encoder"),
            });
        let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
        let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
        let mut report = route.encode(
            &mut self.line,
            &mut encoder,
            &plan,
            encoded_clear(background),
        )?;
        report.compute_calls = compute
            .curve_compute_calls
            .saturating_add(compute.dash_compute_calls);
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
        self.last_depth_report = Some(report.clone());
        // The ordinary frame statistics describe the sRGB target this entry
        // never encoded.
        self.last_frame_stats = None;
        Ok(report)
    }

    /// Composite route wrapper so the strategy entry stays readable.
    #[cfg(feature = "experimental-composite")]
    fn draw_composite_route(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: &[FrameSlot],
        layers: &[crate::render::composite::LayerPaint],
    ) -> Result<crate::render::composite::FrameReport, RenderError> {
        let background = crate::render::composite::Background {
            color: crate::render::composite::Srgba8 {
                r: self.background_srgb8[0],
                g: self.background_srgb8[1],
                b: self.background_srgb8[2],
                a: self.background_srgb8[3],
            },
        };
        self.draw_frame_composite(lines, paths, slots, layers, background)
    }
}
