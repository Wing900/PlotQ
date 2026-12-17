//! Offscreen owner of one typed rect/stroke/text Figure transaction.
//! Single- or four-sample composition, resolving once after the ordered pass.
use super::super::upload_recovery;

use crate::render::chart::figure::{FigureFrame, FigureFrameReceipt, FigurePrimitive};
#[cfg(any(feature = "gpu-marker", feature = "experimental-depth"))]
use crate::render::core::memory::upload::FrameToken;
#[cfg(feature = "gpu-marker")]
use crate::render::primitives::marker::MarkerRenderer;
use crate::render::{LineFrameStats, LineTargetInfo, OffscreenRenderer, RenderError};
use crate::text::TextService;

impl OffscreenRenderer {
    pub(crate) fn draw_composition_transaction(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: super::CompositionResources<'_>,
        #[cfg(feature = "experimental-depth")] output: Option<(
            &crate::render::backends::FigureSurface,
            &wgpu::SurfaceTexture,
        )>,
        timestamps: Option<&wgpu::QuerySet>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        #[cfg(all(feature = "test-hooks", feature = "experimental-depth"))]
        let failure = self.composition_failure.take();
        #[cfg(feature = "experimental-depth")]
        let scene_requests = resources.scenes3d;
        let resources = resources.figure;
        let paths = resources.paths;
        #[cfg(feature = "gpu-marker")]
        let markers = resources.markers;
        #[cfg(feature = "gpu-image")]
        let images = resources.images;
        #[cfg(feature = "gpu-fill")]
        let fills = resources.fills;
        let _ = resources._lifetime;
        let metadata = frame.prepare(self.width, self.height, paths.len())?;
        #[cfg(feature = "experimental-depth")]
        let mut scenes = crate::render::backends::scene3d::Scene3dBatch::preflight(
            self,
            scene_requests,
            &frame,
            &metadata.actions,
        )?;
        // Deliver completed mapping/submission callbacks before retaining the
        // next text frame. Poll is nonblocking: ordinary draws never wait for
        // GPU completion, and only confirmed work can release atlas pins.
        let text_prepared = !frame.labels.is_empty()
            || self
                .resident_text
                .as_ref()
                .is_some_and(|overlay| overlay.has_labels());
        self.poll_text_submission_room(text_prepared)?;
        #[cfg(feature = "gpu-image")]
        let image_items = super::figure_images::preflight(
            &frame,
            images.as_ref(),
            &metadata.actions,
            [self.width, self.height],
        )?;
        #[cfg(feature = "gpu-marker")]
        let marker_items = super::figure_markers::preflight(&frame, markers.as_ref())?;
        #[cfg(feature = "gpu-fill")]
        let fill_items = super::figure_fills::preflight(
            &frame,
            fills.as_ref(),
            &metadata.actions,
            [self.width, self.height],
        )?;
        #[cfg(feature = "gpu-fill")]
        if !fill_items.is_empty() && self.figure_fill.is_none() {
            self.figure_fill = Some(
                crate::render::primitives::fill::FillRenderer::new_for_target(
                    &self.device,
                    crate::render::TARGET_FORMAT,
                    self.info.sample_count,
                )
                .map_err(|e| RenderError::Figure(e.to_string()))?,
            );
        }
        #[cfg(feature = "gpu-image")]
        if !image_items.is_empty() && self.figure_image.is_none() {
            self.figure_image = Some(
                crate::render::primitives::image::ImageRenderer::new_for_target(
                    &self.device,
                    crate::render::TARGET_FORMAT,
                    None,
                    self.info.sample_count,
                )
                .map_err(|e| RenderError::Figure(e.to_string()))?,
            );
        }
        #[cfg(feature = "gpu-marker")]
        if !marker_items.is_empty() && self.figure_marker.is_none() {
            self.figure_marker = Some(
                MarkerRenderer::new_for_target(
                    &self.device,
                    crate::render::TARGET_FORMAT,
                    None,
                    self.info.sample_count,
                )
                .map_err(|e| RenderError::Figure(e.to_string()))?,
            );
        }
        let rect_buffer_bytes = if !metadata.rect_bytes.is_empty() {
            if self.figure_rect.is_none() {
                self.figure_rect = Some(
                    crate::render::primitives::rect::RectRenderer::new(
                        &self.device,
                        crate::render::TARGET_FORMAT,
                        self.info.sample_count,
                    )
                    .map_err(|e| RenderError::Figure(e.to_string()))?,
                );
            }
            self.figure_rect
                .as_mut()
                .ok_or_else(|| RenderError::Figure("missing rectangle renderer".into()))?
                .prepare(&self.device, &metadata.rect_bytes)
                .map_err(|e| RenderError::Figure(e.to_string()))?
        } else {
            0
        };
        if text_prepared && self.info.sample_count == 4 {
            self.resident_text
                .as_mut()
                .ok_or_else(|| RenderError::Figure("resident text is not initialized".into()))?
                .prepare_msaa4(&self.device, crate::render::TARGET_FORMAT)
                .map_err(|e| RenderError::Figure(e.to_string()))?;
        }
        if text_prepared && let Err(error) = self.prepare_resident_text(service, frame.labels) {
            self.abort_resident_text();
            return Err(RenderError::Figure(error.to_string()));
        }
        #[cfg(feature = "experimental-depth")]
        let alpha_frame = frame
            .strokes
            .iter()
            .any(|request| request.line.style().color[3] != 1.0)
            || paths
                .iter()
                .any(|request| request.path.style().color[3] != 1.0);
        #[cfg(not(feature = "experimental-depth"))]
        let alpha_frame = false;
        #[cfg(feature = "experimental-depth")]
        let prepare = if alpha_frame {
            crate::render::primitives::stroke::LineRenderer::prepare_frame_experimental
        } else {
            crate::render::primitives::stroke::LineRenderer::prepare_frame_unified
        };
        #[cfg(not(feature = "experimental-depth"))]
        let prepare = crate::render::primitives::stroke::LineRenderer::prepare_frame_unified;
        let plan = match prepare(
            &mut self.line,
            &self.device,
            &self.queue,
            LineTargetInfo {
                width: self.width,
                height: self.height,
                sample_count: self.info.sample_count,
            },
            frame.strokes,
            paths,
            &metadata.slots,
        ) {
            Ok(plan) => plan,
            Err(error) => {
                if text_prepared {
                    self.abort_resident_text();
                }
                return Err(error.into());
            }
        };
        #[cfg(feature = "gpu-marker")]
        let marker_token = FrameToken::new(plan.frame_id());
        let mut retained =
            super::retained::Retained::next(self.retained.take(), self, &frame, &plan);
        let result = (|| {
            // Validate the native generation/selection before any pass begins.
            self.line.validate_plan(&plan)?;
            if let Some(state) = &mut retained {
                state.allocate(self)?;
            }
            #[cfg(feature = "experimental-depth")]
            if scenes.has_views() {
                let mut uploads = self.line.shared_uploads(&plan)?;
                scenes.prepare(self, &mut uploads, FrameToken::new(plan.frame_id()))?;
                #[cfg(feature = "test-hooks")]
                if matches!(failure, Some(super::CompositionFailure::UploadPressure)) {
                    uploads.refuse_next_flush_for_probe();
                }
            }
            #[cfg(feature = "experimental-depth")]
            if scenes.has_visible_views() && self.composition_depth.is_none() {
                self.composition_depth = Some(
                    self.device
                        .create_texture(&wgpu::TextureDescriptor {
                            label: Some("PlotQ composition shared depth scratch"),
                            size: wgpu::Extent3d {
                                width: self.width,
                                height: self.height,
                                depth_or_array_layers: 1,
                            },
                            mip_level_count: 1,
                            sample_count: self.info.sample_count,
                            dimension: wgpu::TextureDimension::D2,
                            format: crate::render::primitives::mesh3d::DEPTH_FORMAT,
                            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                            view_formats: &[],
                        })
                        .create_view(&Default::default()),
                );
            }
            #[cfg(feature = "experimental-depth")]
            if alpha_frame {
                if self.figure_alpha.is_none() {
                    self.figure_alpha = Some(super::figure_alpha::FigureAlpha::new(
                        &self.device,
                        &self.line,
                        [self.width, self.height],
                        self.info.sample_count,
                    )?);
                }
                self.figure_alpha
                    .as_mut()
                    .ok_or_else(|| RenderError::Figure("missing alpha coverage".into()))?
                    .ensure_dash(&self.device, &self.line)?;
            }
            #[cfg(feature = "gpu-marker")]
            let mut marker_stats = if let (Some(source), Some(renderer)) =
                (markers.as_ref(), self.figure_marker.as_mut())
            {
                let mut uploads = self.line.shared_uploads(&plan)?;
                Some(
                    renderer
                        .prepare_transformed(
                            crate::render::primitives::marker::resources::MarkerPrepareContext {
                                device: &self.device,
                                queue: &self.queue,
                                uploads: &mut uploads,
                                token: marker_token,
                                scene: source.scene,
                                size: [self.width, self.height],
                            },
                            &marker_items,
                        )
                        .map_err(|e| RenderError::Figure(e.to_string()))?,
                )
            } else {
                markers.as_ref().map(|_| Default::default())
            };
            #[cfg(feature = "gpu-fill")]
            let mut fill_stats = if let (Some(source), Some(renderer)) =
                (fills.as_ref(), self.figure_fill.as_mut())
            {
                let ordered: Vec<_> = fill_items
                    .iter()
                    .map(|p| (p.request.handle, 0, true))
                    .collect();
                let views: Vec<_> = fill_items.iter().map(|p| p.request.transform).collect();
                let fallback = crate::solve::LinearTransform::new(
                    [0., 1.],
                    [0., 1.],
                    [f64::from(self.width), f64::from(self.height)],
                )
                .map_err(|e| RenderError::Figure(e.to_string()))?;
                let mut uploads = self.line.shared_uploads(&plan)?;
                Some(
                    renderer
                        .prepare_transformed(
                            &self.device,
                            &self.queue,
                            &mut uploads,
                            crate::render::primitives::fill::FillFrameInput {
                                scene: source.scene,
                                transform: fallback,
                                size: [self.width, self.height],
                                ordered: &ordered,
                            },
                            &views,
                        )
                        .map_err(|e| RenderError::Figure(e.to_string()))?,
                )
            } else {
                fills.as_ref().map(|_| Default::default())
            };
            #[cfg(feature = "gpu-image")]
            let mut image_stats = if let (Some(source), Some(renderer)) =
                (images.as_ref(), self.figure_image.as_mut())
            {
                renderer.begin_frame(source.scene.slot_count());
                renderer.retain_scene(source.scene);
                let mut uploads = self.line.shared_uploads(&plan)?;
                let mut stats = crate::render::primitives::image::ImageStats::default();
                for prepared in &image_items {
                    let request = &prepared.request;
                    renderer
                        .note_slot(request.handle.slot)
                        .map_err(|e| RenderError::Figure(e.to_string()))?;
                    stats.add(
                        &renderer
                            .prepare_one(
                                &self.device,
                                &self.queue,
                                &mut uploads,
                                source.scene,
                                request.handle,
                                &request.draw,
                                request.transform,
                                [self.width, self.height],
                                0.,
                            )
                            .map_err(|e| RenderError::Figure(e.to_string()))?,
                    );
                }
                stats.texture_copies = uploads.texture_copy_count();
                stats.staged_texture_bytes = uploads.texture_byte_count();
                stats.texture_ops = uploads.texture_op_count();
                Some(stats)
            } else {
                images.as_ref().map(|_| Default::default())
            };
            if text_prepared {
                let overlay = self.resident_text.as_ref().ok_or_else(|| {
                    RenderError::Figure("resident text is not initialized".into())
                })?;
                for item in frame.items {
                    if let FigurePrimitive::Text(id) = item.primitive {
                        overlay
                            .validate_selection(&[id])
                            .map_err(|e| RenderError::Figure(e.to_string()))?;
                    }
                }
            }
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("PlotQ ordered Figure"),
                });
            if let Some(queries) = timestamps {
                encoder.write_timestamp(queries, 0);
            }
            let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
            #[cfg(feature = "experimental-join-filter")]
            let compute = {
                let mut stats = compute;
                // Retained::next already excludes clips, partial runs, dashes,
                // transparency, backdrops and targets other than 4x MSAA.
                if output.is_none()
                    && frame.items.len() == 1
                    && retained.as_ref().is_some_and(|r| r.layer.is_none())
                    && self.info.backend == "Metal"
                    && self.info.adapter == "Apple M3"
                    && self.adapter.get_downlevel_capabilities().flags.contains(
                        wgpu::DownlevelFlags::INDIRECT_EXECUTION
                            | wgpu::DownlevelFlags::COMPUTE_SHADERS,
                    )
                    && let [request] = frame.strokes
                    && self.line.filter_joins(
                        &self.device,
                        &self.queue,
                        &mut encoder,
                        &plan,
                        request,
                    )
                {
                    stats.join_filter_calls = 1;
                }
                stats
            };
            #[cfg(feature = "experimental-depth")]
            if scenes.has_views() {
                if !self.line.shared_uploads(&plan)?.last_flush().is_encoded() {
                    return Err(RenderError::FrameBusy);
                }
                scenes.encode_compute(&mut encoder);
            }
            let mut prepared = plan.stats();
            prepared.copy_commands = self.line.upload_copy_count();
            let bindings = if text_prepared {
                let overlay = self
                    .resident_text
                    .as_mut()
                    .ok_or_else(|| RenderError::Figure("resident text disappeared".into()))?;
                upload_recovery::encode_resident_upload_recovery(
                    overlay,
                    &self.queue,
                    &mut encoder,
                );
                let flush = overlay.flush_uploads(&mut encoder);
                if !flush.is_encoded() {
                    return Err(RenderError::Figure(format!(
                        "resident uploads refused: {flush:?}"
                    )));
                }
                Some(overlay.bindings(&self.device, &self.queue))
            } else {
                None
            };
            let graphics = self.encode_composition_graphics(
                &mut encoder,
                super::encode::GraphicsInput {
                    #[cfg(feature = "experimental-join-filter")]
                    filtered: compute.join_filter_calls != 0,
                    retained: retained.as_ref(),
                    frame: &frame,
                    metadata: &metadata,
                    plan: &plan,
                    bindings: bindings.as_ref(),
                    alpha_frame,
                    paths,
                    #[cfg(feature = "experimental-depth")]
                    scenes: &scenes,
                    #[cfg(all(feature = "test-hooks", feature = "experimental-depth"))]
                    failure,
                    #[cfg(not(feature = "experimental-depth"))]
                    _scene_lifetime: std::marker::PhantomData,
                    #[cfg(feature = "gpu-image")]
                    image_items: &image_items,
                    #[cfg(feature = "gpu-fill")]
                    fill_items: &fill_items,
                },
            )?;
            let render_passes = graphics.passes;
            #[cfg(feature = "experimental-depth")]
            let render_passes = render_passes + u64::from(output.is_some());
            #[cfg(feature = "gpu-marker")]
            if let Some(stats) = marker_stats.as_mut() {
                stats.draws += graphics.marker_draws;
            }
            #[cfg(feature = "gpu-image")]
            if let Some(stats) = image_stats.as_mut() {
                stats.draws += graphics.image_draws;
            }
            #[cfg(feature = "gpu-fill")]
            if let Some(stats) = fill_stats.as_mut() {
                stats.draws += graphics.fill_draws;
            }
            // All fallible encoding finished. Claim recovery after current
            // slot acquisition, then execute its prefix before current uploads.
            // Multiple command buffers still reach ONE Queue::submit call.
            #[cfg(feature = "experimental-depth")]
            if let Some((surface, texture)) = output {
                surface.encode(&mut encoder, texture)?;
            }
            if let Some(queries) = timestamps {
                encoder.write_timestamp(queries, 1);
            }
            #[cfg(feature = "experimental-depth")]
            let scene_receipts = scenes.receipts();
            let frame_commands = encoder.finish();
            let recovery =
                upload_recovery::prepare_upload_recovery(&mut self.line, &self.device, &self.queue);
            let command_buffers = 1 + u64::from(recovery.is_some());
            let submission = self
                .queue
                .submit(recovery.into_iter().chain([frame_commands]));
            #[cfg(feature = "experimental-depth")]
            scenes.commit();
            self.line.commit_submission_validated(&self.queue, &plan);
            #[cfg(feature = "gpu-marker")]
            if markers.is_some()
                && let Some(renderer) = self.figure_marker.as_mut()
            {
                renderer.commit(marker_token);
            }
            #[cfg(feature = "gpu-image")]
            if let Some(source) = images.as_ref()
                && let Some(renderer) = self.figure_image.as_mut()
            {
                renderer.commit(source.scene);
            }
            #[cfg(feature = "gpu-fill")]
            if fills.is_some()
                && let Some(renderer) = self.figure_fill.as_mut()
            {
                renderer.commit();
            }
            self.retained = retained;
            self.last_draw_submission = Some(submission);
            self.readback_needs_frame = false;
            // Do not expose stale CPU stage timings from a previous entry.
            self.last_draw_cpu = None;
            let resident = if text_prepared {
                if let Some(overlay) = self.resident_text.as_mut() {
                    overlay.note_submitted();
                }
                Some(self.finish_resident_text())
            } else {
                None
            };
            let strokes = LineFrameStats {
                prepared,
                compute,
                encoded: graphics.lines,
            };
            self.last_line_stats = Some(prepared);
            self.last_frame_stats = Some(strokes);
            Ok(FigureFrameReceipt {
                clear_count: 1 + u64::from(self.retained.as_ref().is_some_and(|s| s.build)),
                render_passes,
                frame_submissions: 1,
                command_buffers,
                rect_draws: graphics.rect_draws,
                rect_buffer_bytes,
                strokes,
                resident,
                #[cfg(feature = "gpu-marker")]
                markers: marker_stats,
                #[cfg(feature = "gpu-image")]
                images: image_stats,
                #[cfg(feature = "gpu-fill")]
                fills: fill_stats,
                #[cfg(feature = "experimental-depth")]
                scenes3d: scene_receipts,
            })
        })();
        if result.is_err() {
            self.line.abort_compute_validated(&plan);
            #[cfg(feature = "gpu-fill")]
            if fills.is_some()
                && let Some(renderer) = self.figure_fill.as_mut()
            {
                renderer.abort();
            }
            #[cfg(feature = "gpu-marker")]
            if markers.is_some()
                && let Some(renderer) = self.figure_marker.as_mut()
            {
                renderer.abort(marker_token);
            }
            #[cfg(feature = "gpu-image")]
            if images.is_some()
                && let Some(renderer) = self.figure_image.as_mut()
            {
                renderer.abort();
            }
            if text_prepared {
                self.abort_resident_text();
            }
        }
        result
    }
}
