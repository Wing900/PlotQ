//! Offscreen owner of one typed rect/stroke/text Figure transaction.
//! Single- or four-sample composition, resolving once after the ordered pass.
use super::super::upload_recovery;
use crate::draw::clip::ScissorAction;
use crate::render::chart::figure::{
    FigureFrame, FigureFrameReceipt, FigurePrimitive, FigureResources,
};
use crate::render::{
    LineEncodeStats, LineFrameStats, LineTargetInfo, OffscreenRenderer, RenderError,
};
#[cfg(feature = "gpu-marker")]
use crate::render::{
    chart::figure::FigureMarkers, core::memory::upload::FrameToken,
    primitives::marker::MarkerRenderer,
};
use crate::text::TextService;

impl OffscreenRenderer {
    /// Prepare every item, then interleave strokes and resident labels in one pass.
    ///
    /// Explicit painter order and independent stroke transforms are retained.
    /// No wait/readback occurs. A refusal before submit leaves previous pixels
    /// intact; staged text/stroke uploads are aborted through their native owners.
    /// An initialized resident overlay is required when labels are supplied.
    /// Resident polygon fills require explicit FigureFills authority.
    pub fn draw_figure(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_figure_with_resources(frame, service, FigureResources::default())
    }

    /// Draw resident collections interleaved with every other Figure primitive.
    /// Collection views are independent; upload/submit ownership is shared.
    #[cfg(feature = "gpu-marker")]
    pub fn draw_figure_with_markers(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        markers: FigureMarkers<'_>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_figure_with_resources(
            frame,
            service,
            FigureResources {
                markers: Some(markers),
                ..Default::default()
            },
        )
    }

    /// Draw all borrowed native authorities in one ordered Figure transaction.
    /// Image and marker views are independent; uploads, pass and submit are shared.
    pub fn draw_figure_with_resources(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: FigureResources<'_>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        self.draw_figure_transaction(
            frame,
            service,
            resources,
            #[cfg(feature = "experimental-depth")]
            None,
        )
    }

    pub(crate) fn draw_figure_transaction(
        &mut self,
        frame: FigureFrame<'_>,
        service: &mut TextService,
        resources: FigureResources<'_>,
        #[cfg(feature = "experimental-depth")] output: Option<(
            &crate::render::backends::FigureSurface,
            &wgpu::SurfaceTexture,
        )>,
    ) -> Result<FigureFrameReceipt, RenderError> {
        #[cfg(feature = "gpu-marker")]
        let markers = resources.markers;
        #[cfg(feature = "gpu-image")]
        let images = resources.images;
        #[cfg(feature = "gpu-fill")]
        let fills = resources.fills;
        let _ = resources._lifetime;
        let metadata = frame.prepare(self.width, self.height)?;
        // Deliver completed mapping/submission callbacks before retaining the
        // next text frame. Poll is nonblocking: ordinary draws never wait for
        // GPU completion, and only confirmed work can release atlas pins.
        self.poll_text_submission_room(!frame.labels.is_empty())?;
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
        if fills.is_some() && self.figure_fill.is_none() {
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
        if images.is_some() && self.figure_image.is_none() {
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
        if markers.is_some() && self.figure_marker.is_none() {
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
        let text_prepared = !frame.labels.is_empty();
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
            .any(|request| request.line.style().color[3] != 1.0);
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
            &[],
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
        let result = (|| {
            // Validate the native generation/selection before any pass begins.
            self.line.validate_plan(&plan)?;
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
            let mut marker_stats = if let Some(source) = markers.as_ref() {
                let mut uploads = self.line.shared_uploads(&plan)?;
                Some(
                    self.figure_marker
                        .as_mut()
                        .ok_or_else(|| RenderError::Figure("missing marker renderer".into()))?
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
                None
            };
            #[cfg(feature = "gpu-fill")]
            let mut fill_stats = if let Some(source) = fills.as_ref() {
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
                    self.figure_fill
                        .as_mut()
                        .ok_or_else(|| RenderError::Figure("missing fill renderer".into()))?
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
                None
            };
            #[cfg(feature = "gpu-image")]
            let mut image_stats = if let Some(source) = images.as_ref() {
                let renderer = self
                    .figure_image
                    .as_mut()
                    .ok_or_else(|| RenderError::Figure("missing image renderer".into()))?;
                renderer.begin_frame(source.scene.slot_count());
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
                None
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
                    label: Some("GX ordered Figure"),
                });
            let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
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
            let mut rect_draws = 0;
            let mut render_passes = 0;
            let encoded = {
                let (view, resolve_target) = match self.multisampled.as_ref() {
                    Some(msaa) => (msaa, Some(&self.resolved_view)),
                    None => (&self.resolved_view, None),
                };
                let mut encoded = LineEncodeStats::default();
                let mut stroke_draw_index = 0;
                let mut rect_index = 0;
                #[cfg(feature = "gpu-marker")]
                let mut marker_index = 0;
                #[cfg(feature = "gpu-image")]
                let mut image_index = 0;
                #[cfg(feature = "gpu-fill")]
                let mut fill_index = 0;
                let mut cursor = 0;
                let mut first = true;
                // Only transparent strokes need their own sample-depth union.
                // Opaque strokes and other primitives retain painter order in
                // the surrounding ordinary chunks, even in a mixed Figure.
                let needs_depth = |index: usize| {
                    alpha_frame
                        && frame
                            .items
                            .get(index)
                            .is_some_and(|item| match item.primitive {
                                FigurePrimitive::Stroke(stroke) => {
                                    frame.strokes[stroke as usize].line.style().color[3] != 1.0
                                }
                                _ => false,
                            })
                };
                while first || cursor < frame.items.len() {
                    let depth_stroke = needs_depth(cursor);
                    let end = if depth_stroke {
                        cursor + 1
                    } else if alpha_frame {
                        (cursor..frame.items.len())
                            .find(|&index| needs_depth(index))
                            .unwrap_or(frame.items.len())
                    } else {
                        frame.items.len()
                    };
                    #[cfg(feature = "experimental-depth")]
                    let depth_attachment = if depth_stroke {
                        Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &self
                                .figure_alpha
                                .as_ref()
                                .ok_or_else(|| {
                                    RenderError::Figure("missing alpha coverage".into())
                                })?
                                .depth,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        })
                    } else {
                        None
                    };
                    #[cfg(not(feature = "experimental-depth"))]
                    let depth_attachment = None;
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("GX ordered Figure pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            // Keep all samples resident until the final chunk.
                            resolve_target: if end == frame.items.len() {
                                resolve_target
                            } else {
                                None
                            },
                            ops: wgpu::Operations {
                                load: if first {
                                    wgpu::LoadOp::Clear(self.background)
                                } else {
                                    wgpu::LoadOp::Load
                                },
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: depth_attachment,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    render_passes += 1;
                    for (item, action) in frame.items[cursor..end]
                        .iter()
                        .zip(&metadata.actions[cursor..end])
                    {
                        match item.primitive {
                            FigurePrimitive::Rect(_) => {
                                if metadata.rect_visible[rect_index]
                                    && let ScissorAction::Set(rect) = action
                                {
                                    let (x, y, width, height) = rect.as_wgpu_tuple();
                                    pass.set_scissor_rect(x, y, width, height);
                                    self.figure_rect
                                        .as_ref()
                                        .ok_or_else(|| {
                                            RenderError::Figure(
                                                "missing prepared rectangles".into(),
                                            )
                                        })?
                                        .encode(&mut pass, rect_index as u32);
                                    rect_draws += 1;
                                }
                                rect_index += 1;
                            }
                            FigurePrimitive::Stroke(_) => {
                                let stats = {
                                    #[cfg(feature = "experimental-depth")]
                                    {
                                        if depth_stroke {
                                            let mut stats = LineEncodeStats::default();
                                            stats.record(
                                                self.line.encode_slot_depth(
                                                    &mut pass,
                                                    &plan,
                                                    stroke_draw_index,
                                                    &self
                                                        .figure_alpha
                                                        .as_ref()
                                                        .ok_or_else(|| {
                                                            RenderError::Figure(
                                                                "missing alpha coverage".into(),
                                                            )
                                                        })?
                                                        .stages,
                                                    0.0,
                                                )?,
                                            );
                                            stats
                                        } else {
                                            self.line.encode_slot_tracked(
                                                &mut pass,
                                                &plan,
                                                stroke_draw_index,
                                            )?
                                        }
                                    }
                                    #[cfg(not(feature = "experimental-depth"))]
                                    {
                                        self.line.encode_slot_tracked(
                                            &mut pass,
                                            &plan,
                                            stroke_draw_index,
                                        )?
                                    }
                                };
                                encoded.add(&stats);
                                stroke_draw_index += 1;
                            }
                            #[cfg(feature = "gpu-marker")]
                            FigurePrimitive::Marker(_) => {
                                let drawn = self
                                    .figure_marker
                                    .as_ref()
                                    .ok_or_else(|| {
                                        RenderError::Figure("missing prepared markers".into())
                                    })?
                                    .encode_count(&mut pass, marker_index)
                                    .map_err(|e| RenderError::Figure(e.to_string()))?;
                                if let Some(stats) = marker_stats.as_mut() {
                                    stats.draws += drawn;
                                }
                                marker_index += 1;
                            }
                            #[cfg(feature = "gpu-image")]
                            FigurePrimitive::Image(_) => {
                                let drawn = self
                                    .figure_image
                                    .as_ref()
                                    .ok_or_else(|| {
                                        RenderError::Figure("missing prepared images".into())
                                    })?
                                    .encode(
                                        &mut pass,
                                        image_index,
                                        [self.width, self.height],
                                        image_items[image_index].clip,
                                    )
                                    .map_err(|e| RenderError::Figure(e.to_string()))?;
                                if drawn && let Some(stats) = image_stats.as_mut() {
                                    stats.draws += 1;
                                }
                                image_index += 1;
                            }
                            #[cfg(feature = "gpu-fill")]
                            FigurePrimitive::Fill(_) => {
                                let drawn = self
                                    .figure_fill
                                    .as_ref()
                                    .ok_or_else(|| {
                                        RenderError::Figure("missing prepared fills".into())
                                    })?
                                    .encode_figure_run(
                                        &mut pass,
                                        fill_index,
                                        fill_items[fill_index].run,
                                        [self.width, self.height],
                                        fill_items[fill_index].clip,
                                    )
                                    .map_err(|e| RenderError::Figure(e.to_string()))?;
                                if drawn && let Some(stats) = fill_stats.as_mut() {
                                    stats.draws += 1;
                                }
                                fill_index += 1;
                            }
                            FigurePrimitive::Text(id) => {
                                if let ScissorAction::Set(rect) = action {
                                    let (x, y, width, height) = rect.as_wgpu_tuple();
                                    pass.set_scissor_rect(x, y, width, height);
                                    let overlay = self.resident_text.as_ref().ok_or_else(|| {
                                        RenderError::Figure("missing prepared text".into())
                                    })?;
                                    let bindings = bindings.as_ref().ok_or_else(|| {
                                        RenderError::Figure("missing text bindings".into())
                                    })?;
                                    if self.info.sample_count == 4 {
                                        overlay.encode_selected_msaa4(&mut pass, bindings, &[id])
                                    } else {
                                        overlay.encode_selected(&mut pass, bindings, &[id])
                                    }
                                    .map_err(|e| RenderError::Figure(e.to_string()))?;
                                }
                            }
                        }
                    }
                    cursor = end;
                    first = false;
                }
                encoded
            };
            // All fallible encoding finished. Claim recovery after current
            // slot acquisition, then execute its prefix before current uploads.
            // Multiple command buffers still reach ONE Queue::submit call.
            #[cfg(feature = "experimental-depth")]
            if let Some((surface, texture)) = output {
                surface.encode(&mut encoder, texture)?;
                render_passes += 1;
            }
            let frame_commands = encoder.finish();
            let recovery =
                upload_recovery::prepare_upload_recovery(&mut self.line, &self.device, &self.queue);
            let command_buffers = 1 + u64::from(recovery.is_some());
            let submission = self
                .queue
                .submit(recovery.into_iter().chain([frame_commands]));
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
            self.last_draw_submission = Some(submission);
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
                encoded,
            };
            self.last_line_stats = Some(prepared);
            self.last_frame_stats = Some(strokes);
            Ok(FigureFrameReceipt {
                clear_count: 1,
                render_passes,
                frame_submissions: 1,
                command_buffers,
                rect_draws,
                rect_buffer_bytes,
                strokes,
                resident,
                #[cfg(feature = "gpu-marker")]
                markers: marker_stats,
                #[cfg(feature = "gpu-image")]
                images: image_stats,
                #[cfg(feature = "gpu-fill")]
                fills: fill_stats,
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
