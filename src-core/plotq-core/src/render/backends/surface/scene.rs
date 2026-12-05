//! Direct GPU presentation of mixed scenes, sharing the offscreen scene contract.
use crate::render::backends::offscreen::depth::{
    DepthPresent, DepthRoute, check_slots, check_support, encoded_clear,
};
use crate::render::backends::{scene, upload_recovery};
use crate::render::{PresentOutcome, RenderError, SceneFrame, SceneReport, SurfaceRenderer};

impl SurfaceRenderer<'_> {
    /// Draw a mixed scene directly to the surface. No pixel readback occurs.
    pub fn draw_scene_depth(
        &mut self,
        frame: SceneFrame<'_>,
    ) -> Result<(PresentOutcome, Option<SceneReport>), RenderError> {
        self.draw_scene_inner(
            frame,
            #[cfg(feature = "gpu-text")]
            None,
        )
    }
    /// Draw fills/strokes and a prepared text overlay in one submission.
    #[cfg(feature = "gpu-text")]
    pub fn draw_scene_depth_with_text_batch(
        &mut self,
        frame: SceneFrame<'_>,
        text: crate::render::primitives::text::TextBatchTransaction,
    ) -> Result<(PresentOutcome, Option<SceneReport>), RenderError> {
        self.draw_scene_inner(frame, Some(text))
    }
    fn draw_scene_inner(
        &mut self,
        frame: SceneFrame<'_>,
        #[cfg(feature = "gpu-text")] mut text: Option<
            crate::render::primitives::text::TextBatchTransaction,
        >,
    ) -> Result<(PresentOutcome, Option<SceneReport>), RenderError> {
        self.last_depth_report = None;
        self.last_frame_stats = None;
        self.last_ordered_timing = None;
        if self.suspended {
            return Ok((PresentOutcome::Skipped, None));
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        check_support(
            self.samples,
            self.background_srgb8,
            frame.lines,
            frame.paths,
        )
        .map_err(RenderError::DepthUnsupported)?;
        check_slots(frame.lines, frame.paths, frame.stroke_slots)
            .map_err(RenderError::DepthUnsupported)?;
        let acquired = match self.acquire() {
            crate::render::backends::surface::Acquired::Frame(frame) => frame,
            crate::render::backends::surface::Acquired::Skipped => {
                self.skipped_frames += 1;
                return Ok((PresentOutcome::Skipped, None));
            }
            crate::render::backends::surface::Acquired::Failed(error) => return Err(error),
        };
        let size = [self.config.width, self.config.height];
        let mut rebind = false;
        if self.depth.is_none() {
            self.depth = Some(DepthRoute::new(
                &self.device,
                &mut self.line,
                size[0],
                size[1],
            )?);
            rebind = true;
        }
        if self.scene.is_none() {
            self.scene = Some(scene::SceneResources::new(&self.device)?);
        }
        if self.present_bridge.is_none() {
            self.present_bridge = Some(DepthPresent::new(&self.device, self.config.format)?);
            rebind = true;
        }
        let route = self.depth.as_ref().ok_or(RenderError::InvalidSize)?;
        // Resize already refreshes this binding. Stable frames reuse it.
        if rebind {
            self.present_bridge
                .as_mut()
                .ok_or(RenderError::InvalidSize)?
                .rebind(&self.device, route.resolved_view());
        }
        let resources = self.scene.as_mut().ok_or(RenderError::InvalidSize)?;
        let prepare_started = crate::render::core::clock::Instant::now();
        let mut prepared = scene::prepare(
            &self.device,
            &self.queue,
            &mut self.line,
            resources,
            size,
            &frame,
        )?;
        let prepare = prepare_started.elapsed();
        #[cfg(feature = "gpu-marker")]
        let prepared_token =
            crate::render::core::memory::upload::FrameToken::new(prepared.plan.frame_id());
        #[cfg(feature = "gpu-fill")]
        let fill = &mut resources.fill;
        #[cfg(feature = "gpu-image")]
        let image = &resources.image;
        #[cfg(feature = "gpu-marker")]
        let marker = &mut resources.marker;
        let encode_started = crate::render::core::clock::Instant::now();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ mixed scene present"),
            });
        let encoded = (|| {
            let compute = self
                .line
                .encode_compute_tracked(&mut encoder, &prepared.plan)?;
            let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
            if prepared.plan.has_dash() {
                route.ensure_dash_stage(&self.device, &self.line)?;
            }
            let mut depth = route.encode_scene(
                &mut self.line,
                #[cfg(feature = "gpu-fill")]
                fill,
                #[cfg(feature = "gpu-image")]
                image,
                #[cfg(feature = "gpu-marker")]
                marker,
                &mut encoder,
                crate::render::backends::offscreen::depth::SceneEncoding {
                    plan: &prepared.plan,
                    order: frame.order,
                    clear: encoded_clear(self.background_srgb8),
                    #[cfg(feature = "gpu-image")]
                    image_order: frame.image_order,
                    #[cfg(feature = "gpu-image")]
                    image_draws: frame.image_draws,
                },
                #[cfg(feature = "gpu-fill")]
                &mut prepared.fill,
                #[cfg(feature = "gpu-image")]
                &mut prepared.image,
                #[cfg(feature = "gpu-marker")]
                &mut prepared.marker,
            )?;
            depth.compute_calls = compute.curve_compute_calls + compute.dash_compute_calls;
            #[cfg(feature = "gpu-text")]
            if let Some(t) = text.as_mut() {
                let resources = self
                    .depth_text
                    .as_ref()
                    .ok_or(crate::render::primitives::text::TextRenderError::NotInitialized)?;
                t.encode_into(resources, &mut encoder, route.resolved_view())?;
            }
            let view = acquired
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            self.present_bridge
                .as_ref()
                .ok_or(RenderError::InvalidSize)?
                .encode(&mut encoder, &view)?;
            Ok::<_, RenderError>(depth)
        })();
        let mut depth = match encoded {
            Ok(r) => r,
            Err(e) => {
                #[cfg(feature = "gpu-fill")]
                resources.fill.abort();
                #[cfg(feature = "gpu-image")]
                resources.image.abort();
                #[cfg(feature = "gpu-marker")]
                resources.marker.abort(prepared_token);
                self.line.abort_compute_validated(&prepared.plan);
                return Err(e);
            }
        };
        let encode = encode_started.elapsed();
        let submit_started = crate::render::core::clock::Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        self.queue.submit([encoder.finish()]);
        let submit = submit_started.elapsed();
        self.line
            .commit_submission_validated(&self.queue, &prepared.plan);
        #[cfg(feature = "gpu-fill")]
        resources.fill.commit();
        #[cfg(feature = "gpu-image")]
        resources.image.commit(frame.images);
        #[cfg(feature = "gpu-marker")]
        resources.marker.commit(prepared_token);
        #[cfg(feature = "gpu-text")]
        if let Some(t) = text {
            t.commit_after_encode()?;
        }
        self.queue.present(acquired);
        depth.submits = 1;
        depth.present_passes = 1;
        self.last_depth_report = Some(depth.clone());
        Ok((
            PresentOutcome::Submitted,
            Some(SceneReport {
                depth,
                #[cfg(feature = "gpu-fill")]
                fill: prepared.fill,
                #[cfg(feature = "gpu-image")]
                image: prepared.image,
                #[cfg(feature = "gpu-marker")]
                marker: prepared.marker,
                cpu: scene::SceneCpuStages {
                    prepare,
                    encode,
                    submit,
                },
            }),
        ))
    }
}
