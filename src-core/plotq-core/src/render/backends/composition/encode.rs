//! Linear painter-order graphics encoding; one final resolve, no submission.
use crate::draw::clip::ScissorAction;
use crate::render::chart::figure::{FigureFrame, FigurePrimitive, PreparedFigure};
use crate::render::primitives::text::resident::OverlayBindings;
use crate::render::{LineEncodeStats, LineFramePlan, OffscreenRenderer, RenderError};

pub(super) struct GraphicsInput<'a, 'b, 'c> {
    #[cfg(feature = "experimental-join-filter")]
    pub filtered: bool,
    pub retained: Option<&'a super::retained::Retained>,
    pub frame: &'a FigureFrame<'b>,
    pub metadata: &'a PreparedFigure,
    pub plan: &'a LineFramePlan,
    pub bindings: Option<&'a OverlayBindings>,
    pub alpha_frame: bool,
    pub paths: &'a [crate::render::primitives::stroke::CurveRenderRequest<'b>],
    #[cfg(feature = "experimental-depth")]
    pub scenes: &'a crate::render::backends::scene3d::Scene3dBatch<'c>,
    #[cfg(all(feature = "test-hooks", feature = "experimental-depth"))]
    pub failure: Option<super::CompositionFailure>,
    #[cfg(not(feature = "experimental-depth"))]
    pub _scene_lifetime: std::marker::PhantomData<&'c ()>,
    #[cfg(feature = "gpu-image")]
    pub image_items: &'a [super::figure_images::PreparedImage],
    #[cfg(feature = "gpu-fill")]
    pub fill_items: &'a [super::figure_fills::PreparedFill],
}

pub(super) struct GraphicsStats {
    pub lines: LineEncodeStats,
    pub rect_draws: u64,
    pub passes: u64,
    #[cfg(feature = "gpu-marker")]
    pub marker_draws: u64,
    #[cfg(feature = "gpu-image")]
    pub image_draws: u64,
    #[cfg(feature = "gpu-fill")]
    pub fill_draws: u64,
}

impl OffscreenRenderer {
    pub(super) fn encode_composition_graphics(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        input: GraphicsInput<'_, '_, '_>,
    ) -> Result<GraphicsStats, RenderError> {
        let GraphicsInput {
            #[cfg(feature = "experimental-join-filter")]
            filtered,
            retained,
            frame,
            metadata,
            plan,
            bindings,
            alpha_frame,
            paths,
            #[cfg(feature = "experimental-depth")]
            scenes,
            #[cfg(all(feature = "test-hooks", feature = "experimental-depth"))]
            failure,
            #[cfg(not(feature = "experimental-depth"))]
                _scene_lifetime: _,
            #[cfg(feature = "gpu-image")]
            image_items,
            #[cfg(feature = "gpu-fill")]
            fill_items,
        } = input;
        #[cfg(not(feature = "experimental-depth"))]
        let _ = paths;
        let mut rect_draws = 0;
        #[cfg(feature = "gpu-marker")]
        let mut marker_draws = 0;
        #[cfg(feature = "gpu-image")]
        let mut image_draws = 0;
        #[cfg(feature = "gpu-fill")]
        let mut fill_draws = 0;
        let mut render_passes = 0;
        let cached = retained.and_then(|s| s.layer.as_ref().map(|layer| (s, layer)));
        let mut stable_draws = 0;
        if let Some((state, _)) = cached {
            stable_draws = state.populate(self, encoder, plan)?;
            render_passes += u64::from(state.build);
        }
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
                            FigurePrimitive::Path(path) => {
                                paths[path as usize].path.style().color[3] != 1.0
                            }
                            _ => false,
                        })
            };
            let is_scene = |index: usize| -> Option<u32> {
                #[cfg(feature = "experimental-depth")]
                if let Some(item) = frame.items.get(index)
                    && let FigurePrimitive::Scene3d(scene) = item.primitive
                {
                    return Some(scene);
                }
                let _ = index;
                None
            };
            let mut layer = self.backdrop.as_ref();
            if let Some(cache) = layer
                && (cache.prefix > frame.items.len()
                    || (0..frame.items.len()).any(|i| is_scene(i).is_some()))
            {
                return Err(RenderError::Figure("invalid 2D backdrop prefix".into()));
            }
            while first || cursor < frame.items.len() || layer.is_some() {
                // Restore in the first ordinary foreground pass. A transparent
                // stroke requires a separate depth attachment, so in that case
                // the restore pass consumes zero items and the next pass draws it.
                let restore = if layer.is_some_and(|cache| cursor == cache.prefix) {
                    layer.take()
                } else {
                    None
                };
                #[cfg(feature = "experimental-depth")]
                if let Some(index) = is_scene(cursor) {
                    if first {
                        attachment_pass(encoder, view, None, wgpu::LoadOp::Clear(self.background));
                        render_passes += 1;
                        first = false;
                    }
                    if let Some(depth) = self.composition_depth.as_ref() {
                        render_passes += scenes.encode_view(index, encoder, view, depth);
                    } else if scenes.has_visible_views() {
                        return Err(RenderError::Figure("missing composition depth".into()));
                    }
                    #[cfg(feature = "test-hooks")]
                    if matches!(failure, Some(super::CompositionFailure::AfterView(view)) if view==index)
                    {
                        return Err(RenderError::Figure(
                            "injected refusal after scene encoding".into(),
                        ));
                    }
                    cursor += 1;
                    continue;
                }
                let depth_stroke = restore.is_none() && needs_depth(cursor);
                let limit = layer.map_or(frame.items.len(), |cache| cache.prefix);
                let end = if depth_stroke {
                    cursor + 1
                } else {
                    (cursor..limit)
                        .find(|&index| needs_depth(index) || is_scene(index).is_some())
                        .unwrap_or(limit)
                };
                #[cfg(feature = "experimental-depth")]
                let depth_attachment = if depth_stroke {
                    Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self
                            .figure_alpha
                            .as_ref()
                            .ok_or_else(|| RenderError::Figure("missing alpha coverage".into()))?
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
                    label: Some("PlotQ ordered Figure pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: layer.map_or(view, |cache| &cache.view),
                        depth_slice: None,
                        // Keep all samples resident until the final chunk.
                        resolve_target: if layer.is_none() && end == frame.items.len() {
                            resolve_target
                        } else {
                            None
                        },
                        ops: wgpu::Operations {
                            load: if first || restore.is_some() {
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
                if let Some(cache) = restore {
                    cache.restore(&mut pass);
                }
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
                                        RenderError::Figure("missing prepared rectangles".into())
                                    })?
                                    .encode(&mut pass, rect_index as u32);
                                rect_draws += 1;
                            }
                            rect_index += 1;
                        }
                        FigurePrimitive::Stroke(_) | FigurePrimitive::Path(_) => {
                            #[cfg(feature = "experimental-join-filter")]
                            if filtered {
                                encoded.add(&self.line.draw_filtered(&mut pass, plan)?);
                                stroke_draw_index += 1;
                                continue;
                            }
                            if stroke_draw_index == 0
                                && let Some((state, layer)) = cached
                            {
                                layer.restore(&mut pass);
                                let span = state.foreground();
                                if !span.is_empty() {
                                    stable_draws +=
                                        self.line.encode_opaque_span(&mut pass, plan, span)?;
                                }
                                encoded.add(&LineEncodeStats {
                                    slots_total: 1,
                                    slots_prepared: 1,
                                    slots_drawn: 1,
                                    line_draws: stable_draws,
                                    draws_emitted: stable_draws,
                                    ..Default::default()
                                });
                                stroke_draw_index += 1;
                                continue;
                            }
                            let stats = {
                                #[cfg(feature = "experimental-depth")]
                                {
                                    if depth_stroke {
                                        let mut stats = LineEncodeStats::default();
                                        stats.record(
                                            self.line.encode_slot_depth(
                                                &mut pass,
                                                plan,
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
                                            plan,
                                            stroke_draw_index,
                                        )?
                                    }
                                }
                                #[cfg(not(feature = "experimental-depth"))]
                                {
                                    self.line.encode_slot_tracked(
                                        &mut pass,
                                        plan,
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
                            marker_draws += drawn;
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
                            image_draws += u64::from(drawn);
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
                            fill_draws += u64::from(drawn);
                            fill_index += 1;
                        }
                        #[cfg(feature = "experimental-depth")]
                        FigurePrimitive::Scene3d(_) => {
                            return Err(RenderError::Figure("scene inside primitive chunk".into()));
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
            if resolve_target.is_some()
                && frame
                    .items
                    .len()
                    .checked_sub(1)
                    .and_then(is_scene)
                    .is_some()
            {
                attachment_pass(encoder, view, resolve_target, wgpu::LoadOp::Load);
                render_passes += 1;
            }
            encoded
        };
        Ok(GraphicsStats {
            lines: encoded,
            rect_draws,
            passes: render_passes,
            #[cfg(feature = "gpu-marker")]
            marker_draws,
            #[cfg(feature = "gpu-image")]
            image_draws,
            #[cfg(feature = "gpu-fill")]
            fill_draws,
        })
    }
}

fn attachment_pass(
    encoder: &mut wgpu::CommandEncoder,
    color: &wgpu::TextureView,
    resolve: Option<&wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
) {
    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("PlotQ composition attachment boundary"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target: resolve,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
}
