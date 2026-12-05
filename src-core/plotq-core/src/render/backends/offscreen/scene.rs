//! Product fill/stroke coordinator. One upload transport, pass and submit.
use crate::render::backends::offscreen::depth::{
    DepthRoute, check_slots, check_support, encoded_clear,
};
use crate::render::backends::{scene, upload_recovery};
use crate::render::core::clock::Instant;
use crate::render::{DrawCpuStages, OffscreenRenderer, RenderError, SceneFrame, SceneReport};

#[cfg(feature = "gpu-text")]
use crate::render::primitives::text::{
    TextBatchRequest, TextBatchTransaction, TextRenderError, TextResources,
    resident::ResidentFrameReceipt,
};
#[cfg(feature = "gpu-text")]
use crate::text::TextService;

#[cfg(feature = "gpu-text")]
enum SceneText<'a> {
    Prepared(TextBatchTransaction),
    Auto(TextBatchRequest, &'a mut TextService),
}

#[cfg(not(feature = "gpu-text"))]
type ResidentFrameReceipt = ();
type SceneDraw = (SceneReport, Option<ResidentFrameReceipt>);

impl OffscreenRenderer {
    /// Submit a mixed fill/stroke scene with one ordered MSAA pass. Data remains
    /// GPU-resident; readback is explicit through readback_depth afterward.
    pub fn draw_scene_depth(&mut self, frame: SceneFrame<'_>) -> Result<SceneReport, RenderError> {
        self.draw_scene_inner(
            frame,
            #[cfg(feature = "gpu-text")]
            None,
        )
        .map(|(report, _)| report)
    }
    /// Draw the same scene and an identified text overlay with one submission.
    #[cfg(feature = "gpu-text")]
    pub fn draw_scene_depth_with_text_batch(
        &mut self,
        frame: SceneFrame<'_>,
        text: crate::render::primitives::text::TextBatchTransaction,
    ) -> Result<SceneReport, RenderError> {
        self.draw_scene_inner(frame, Some(SceneText::Prepared(text)))
            .map(|(report, _)| report)
    }
    /// Draw the same scene with Resident text when the request is eligible.
    /// The receipt is present only when the Resident path was encoded.
    #[cfg(feature = "gpu-text")]
    pub fn draw_scene_depth_with_text_request(
        &mut self,
        frame: SceneFrame<'_>,
        request: TextBatchRequest,
        service: &mut TextService,
    ) -> Result<(SceneReport, Option<ResidentFrameReceipt>), RenderError> {
        self.draw_scene_inner(frame, Some(SceneText::Auto(request, service)))
    }

    fn draw_scene_inner(
        &mut self,
        frame: SceneFrame<'_>,
        #[cfg(feature = "gpu-text")] text: Option<SceneText<'_>>,
    ) -> Result<SceneDraw, RenderError> {
        #[cfg(feature = "gpu-text")]
        let mut batch = None;
        #[cfg(feature = "gpu-text")]
        let mut resident = false;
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
                label: Some("PlotQ mixed scene coordinator"),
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
            if let Some(text) = text {
                let resolved = route.resolved_view();
                batch = match text {
                    SceneText::Prepared(transaction) => Some(transaction),
                    SceneText::Auto(request, service) => {
                        resident = crate::render::backends::ordered_text::encode(
                            &mut self.depth_resident_text,
                            &self.device,
                            &self.queue,
                            resolved,
                            &mut encoder,
                            (self.width, self.height),
                            &request,
                            service,
                        )?;
                        if resident {
                            self.last_text_stats = None;
                            None
                        } else {
                            if self.depth_text.is_none() {
                                self.depth_text = Some(
                                    TextResources::new(
                                        &self.device,
                                        &self.queue,
                                        crate::render::DEPTH_COLOR_FORMAT,
                                        self.width,
                                        self.height,
                                    )
                                    .map_err(|error| {
                                        RenderError::DeviceRequest(error.to_string())
                                    })?,
                                );
                            }
                            let resources = self
                                .depth_text
                                .as_mut()
                                .ok_or(TextRenderError::NotInitialized)?;
                            let mut transaction = TextBatchTransaction::new(request);
                            transaction.prepare(resources, service, &self.device, &self.queue)?;
                            Some(transaction)
                        }
                    }
                };
                if let Some(transaction) = batch.as_mut() {
                    let resources = self
                        .depth_text
                        .as_ref()
                        .ok_or(TextRenderError::NotInitialized)?;
                    transaction.encode_into(resources, &mut encoder, resolved)?;
                    self.last_text_stats = transaction.overlay_stats();
                }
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
        if let Some(t) = batch {
            t.commit_after_encode()?;
        }
        depth.submits = 1;
        self.last_depth_report = Some(depth.clone());
        self.last_draw_cpu = Some(DrawCpuStages {
            pack: pack + encode,
            write: crate::render::core::clock::Duration::ZERO,
            submit,
        });
        #[cfg(feature = "gpu-text")]
        let receipt = if resident {
            self.depth_resident_text.as_mut().map(|overlay| {
                crate::render::backends::resident_overlay::finish(overlay, &self.queue)
            })
        } else {
            None
        };
        #[cfg(not(feature = "gpu-text"))]
        let receipt = None;
        Ok((
            SceneReport {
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
            },
            receipt,
        ))
    }
}
