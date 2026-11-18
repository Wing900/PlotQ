//! Product fill/stroke coordinator. One upload transport, pass and submit.
use crate::render::backends::offscreen::depth::{
    DepthRoute, check_slots, check_support, encoded_clear,
};
use crate::render::backends::{scene, upload_recovery};
use crate::render::{DrawCpuStages, OffscreenRenderer, RenderError, SceneFrame, SceneReport};
use std::time::Instant;

impl OffscreenRenderer {
    /// Submit a mixed fill/stroke scene with one ordered MSAA pass. Data remains
    /// GPU-resident; readback is explicit through readback_depth afterward.
    pub fn draw_scene_depth(&mut self, frame: SceneFrame<'_>) -> Result<SceneReport, RenderError> {
        self.draw_scene_inner(
            frame,
            #[cfg(feature = "gpu-text")]
            None,
        )
    }
    /// Draw the same scene and an identified text overlay with one submission.
    #[cfg(feature = "gpu-text")]
    pub fn draw_scene_depth_with_text_batch(
        &mut self,
        frame: SceneFrame<'_>,
        text: crate::render::primitives::text::TextBatchTransaction,
    ) -> Result<SceneReport, RenderError> {
        self.draw_scene_inner(frame, Some(text))
    }
    fn draw_scene_inner(
        &mut self,
        frame: SceneFrame<'_>,
        #[cfg(feature = "gpu-text")] mut text: Option<
            crate::render::primitives::text::TextBatchTransaction,
        >,
    ) -> Result<SceneReport, RenderError> {
        self.last_depth_report = None;
        self.last_frame_stats = None;
        self.depth_frame_encoded = false;
        check_support(
            self.info.sample_count,
            self.background_srgb8,
            frame.lines,
            frame.paths,
        )
        .map_err(RenderError::DepthUnsupported)?;
        check_slots(frame.lines, frame.paths, frame.stroke_slots)
            .map_err(RenderError::DepthUnsupported)?;
        if self.depth.is_none() {
            self.depth = Some(DepthRoute::new(
                &self.device,
                &mut self.line,
                self.width,
                self.height,
            )?);
        }
        if self.scene.is_none() {
            self.scene = Some(scene::SceneResources::new(&self.device)?);
        }
        let resources = self.scene.as_mut().ok_or(RenderError::InvalidSize)?;
        let started = Instant::now();
        let mut prepared = scene::prepare(
            &self.device,
            &self.queue,
            &mut self.line,
            resources,
            [self.width, self.height],
            &frame,
        )?;
        #[cfg(feature = "gpu-marker")]
        let prepared_token =
            crate::render::core::memory::upload::FrameToken::new(prepared.plan.frame_id());
        #[cfg(feature = "gpu-fill")]
        let fill = &mut resources.fill;
        #[cfg(feature = "gpu-image")]
        let image = &resources.image;
        #[cfg(feature = "gpu-marker")]
        let marker = &mut resources.marker;
        let pack = started.elapsed();
        self.last_line_stats = Some(prepared.plan.stats());
        self.last_prepare_probe = Some(prepared.plan.prepare_probe());
        let encode_started = Instant::now();
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX mixed scene coordinator"),
            });
        let encoded = (|| {
            let compute = self
                .line
                .encode_compute_tracked(&mut encoder, &prepared.plan)?;
            let route = self.depth.as_mut().ok_or(RenderError::InvalidSize)?;
            if prepared.plan.has_dash() {
                route.ensure_dash_stage(&self.device, &self.line)?;
            }
            let mut report = route.encode_scene(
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
            report.compute_calls = compute.curve_compute_calls + compute.dash_compute_calls;
            #[cfg(feature = "gpu-text")]
            if let Some(t) = text.as_mut() {
                let resources = self
                    .depth_text
                    .as_ref()
                    .ok_or(crate::render::primitives::text::TextRenderError::NotInitialized)?;
                t.encode_into(resources, &mut encoder, route.resolved_view())?;
                self.last_text_stats = t.overlay_stats();
            }
            Ok::<_, RenderError>(report)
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
        let started = Instant::now();
        upload_recovery::submit_upload_recovery(&mut self.line, &self.device, &self.queue);
        self.last_draw_submission = Some(self.queue.submit([encoder.finish()]));
        let submit = started.elapsed();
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
        depth.submits = 1;
        self.last_depth_report = Some(depth.clone());
        self.last_draw_cpu = Some(DrawCpuStages {
            pack: pack + encode,
            write: std::time::Duration::ZERO,
            submit,
        });
        Ok(SceneReport {
            depth,
            #[cfg(feature = "gpu-fill")]
            fill: prepared.fill,
            #[cfg(feature = "gpu-image")]
            image: prepared.image,
            #[cfg(feature = "gpu-marker")]
            marker: prepared.marker,
            cpu: scene::SceneCpuStages {
                prepare: pack,
                encode,
                submit,
            },
        })
    }
}
