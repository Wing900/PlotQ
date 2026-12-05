//! Encode fill, image and stroke batches into one ordered MSAA pass.
use super::*;
#[cfg(feature = "gpu-image")]
use crate::draw::clip::ClipTarget;
use crate::render::SceneItem;
#[cfg(feature = "gpu-fill")]
use crate::render::primitives::fill::{FillRenderer, FillStats};
#[cfg(feature = "gpu-image")]
use crate::render::primitives::image::{ImageRenderer, ImageStats};
#[cfg(feature = "gpu-marker")]
use crate::render::primitives::marker::{MarkerRenderer, MarkerStats};

/// Everything one ordered scene needs to encode.
pub(crate) struct SceneEncoding<'a> {
    pub plan: &'a LineFramePlan,
    pub order: &'a [SceneItem],
    pub clear: wgpu::Color,
    /// Image handles in draw order, for `SceneItem::Image` indices.
    #[cfg(feature = "gpu-image")]
    pub image_order: &'a [crate::render::primitives::image::ImageHandle],
    /// Per-image draw facts, in the same order, for their own clip resolution.
    #[cfg(feature = "gpu-image")]
    pub image_draws: &'a [crate::render::primitives::image::ImageDraw],
}

impl DepthRoute {
    /// Encode the scene into one pass.
    ///
    /// The pass owns the clear, the depth attachment and the MSAA resolve; the
    /// primitives only borrow it. Slot depth comes from [`Self::depth_for`], so
    /// every primitive in the order shares one painter rule.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn encode_scene(
        &self,
        line: &mut LineRenderer,
        #[cfg(feature = "gpu-fill")] fill: &FillRenderer,
        #[cfg(feature = "gpu-image")] image: &ImageRenderer,
        #[cfg(feature = "gpu-marker")] marker: &mut MarkerRenderer,
        encoder: &mut wgpu::CommandEncoder,
        input: SceneEncoding<'_>,
        #[cfg(feature = "gpu-fill")] fill_stats: &mut FillStats,
        #[cfg(feature = "gpu-image")] image_stats: &mut ImageStats,
        #[cfg(feature = "gpu-marker")] marker_stats: &mut MarkerStats,
    ) -> Result<DepthFrameReport, RenderError> {
        let SceneEncoding {
            plan,
            order,
            clear,
            #[cfg(feature = "gpu-image")]
            image_order,
            #[cfg(feature = "gpu-image")]
            image_draws,
        } = input;
        let target = plan.target();
        if target.width != self.targets.width || target.height != self.targets.height {
            return Err(RenderError::InvalidSize);
        }
        let mut report = DepthFrameReport {
            color_passes: 1,
            resolves: 1,
            slots_total: order.len() as u64,
            target_bytes: self.targets.bytes(),
            rank_cap: self.rank_cap,
            z_min: 1.0,
            z_max: 0.0,
            ..Default::default()
        };
        let stats = plan.stats();
        #[allow(unused_mut)]
        let mut upload_bytes = stats.point_upload_bytes
            + stats.run_id_upload_bytes
            + stats.uniform_upload_bytes
            + stats.dash_upload_bytes
            + stats.curve_command_upload_bytes
            + stats.curve_bound_upload_bytes
            + stats.curve_cap_upload_bytes;
        #[allow(unused_mut)]
        let mut buffer_creations = stats.buffer_creations;
        #[allow(unused_mut)]
        let mut planned_draws = u64::from(stats.draw_calls);
        #[cfg(feature = "gpu-fill")]
        {
            upload_bytes += fill_stats.geometry_bytes + fill_stats.parameter_bytes;
            buffer_creations += fill_stats.buffer_creations + fill_stats.bind_group_creations;
            planned_draws += fill.batches.len() as u64;
        }
        #[cfg(feature = "gpu-image")]
        {
            upload_bytes += image_stats.upload_bytes();
            buffer_creations += image_stats.textures_created + image_stats.bind_groups_created;
            planned_draws += image_stats.images;
        }
        #[cfg(feature = "gpu-marker")]
        {
            upload_bytes += marker_stats.upload_bytes();
            buffer_creations +=
                (marker_stats.buffer_creations + marker_stats.bind_group_creations) as u32;
            planned_draws += marker_stats.collections;
        }
        report.upload_bytes = upload_bytes;
        report.buffer_creations = buffer_creations;
        report.planned_draws = planned_draws;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("PlotQ ordered scene"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.targets.color_msaa_view,
                depth_slice: None,
                resolve_target: Some(&self.targets.color_resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.targets.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        // Resolve image clips from the images' own slots and draw rects. The
        // stroke plan's slot list is empty in an Image-only frame and its
        // global cursor is not a stroke draw index, so images must not borrow
        // it. The plan is resolved once, before the pass, from the prepared
        // image order.
        #[cfg(feature = "gpu-image")]
        let image_slots: Vec<u32> = (0..image_stats.images as usize)
            .filter_map(|ordinal| image.slot_of(ordinal))
            .collect();
        #[cfg(feature = "gpu-image")]
        let image_clips = crate::render::primitives::image::resolve_image_clips(
            ClipTarget::new(target.width, target.height).map_err(|_| RenderError::InvalidSize)?,
            &image_slots,
            image_draws,
        )?;
        let mut cursor = 0;
        #[cfg(feature = "gpu-fill")]
        let mut fill_index = 0;
        #[cfg(feature = "gpu-fill")]
        let mut last_fill = None;
        #[cfg(feature = "gpu-image")]
        let mut image_index = 0;
        #[cfg(feature = "gpu-marker")]
        let mut marker_index = 0;
        while cursor < order.len() {
            match order[cursor] {
                #[cfg(feature = "gpu-fill")]
                SceneItem::Fill(_) => {
                    report.slots_drawn += u64::from(fill.drawable(fill_index));
                    let batch = fill.batch_of[fill_index];
                    fill_index += 1;
                    if last_fill != Some(batch)
                        && fill.encode(&mut pass, batch, [target.width, target.height])?
                    {
                        fill_stats.draws += 1;
                    }
                    last_fill = Some(batch);
                    cursor += 1;
                }
                #[cfg(feature = "gpu-image")]
                SceneItem::Image(index) => {
                    #[cfg(feature = "gpu-fill")]
                    {
                        // An image breaks the fill batch: a later fill must
                        // start a new batch, or it would blend before this
                        // image instead of after it.
                        last_fill = None;
                    }
                    let handle = *image_order.get(index).ok_or(RenderError::Image(
                        crate::render::primitives::image::ImageError::StaleHandle,
                    ))?;
                    let clip = image_clips.action(image_index, handle.slot)?;
                    let depth = self.depth_for(cursor)?;
                    if image.encode(&mut pass, image_index, [target.width, target.height], clip)? {
                        image_stats.draws += 1;
                        report.slots_drawn += 1;
                        // The shader wrote exactly this depth, so the report
                        // describes the value the GPU used.
                        report.z_min = report.z_min.min(depth);
                        report.z_max = report.z_max.max(depth);
                    }
                    image_index += 1;
                    cursor += 1;
                }
                #[cfg(feature = "gpu-marker")]
                SceneItem::Marker(_) => {
                    let _ = &marker_stats;
                    #[cfg(feature = "gpu-fill")]
                    {
                        // A marker breaks the fill batch: a later fill must
                        // start a new batch, or it would blend before this
                        // marker instead of after it.
                        last_fill = None;
                    }
                    let depth = self.depth_for(cursor)?;
                    let draws = marker.encode_count(&mut pass, marker_index)?;
                    if draws > 0 {
                        marker_stats.draws += draws;
                        report.slots_drawn += 1;
                        // The shader wrote exactly this depth, so the report
                        // describes the value the GPU used.
                        report.z_min = report.z_min.min(depth);
                        report.z_max = report.z_max.max(depth);
                    }
                    marker_index += 1;
                    cursor += 1;
                }
                SceneItem::Stroke(index) => {
                    #[cfg(feature = "gpu-fill")]
                    {
                        last_fill = None;
                    }
                    let index = index as usize;
                    let slot = plan.ordered_slots()[index];
                    if plan.instance_of(slot).is_some() {
                        let clip = plan.clip_action(index, slot)?;
                        let mut end = cursor + 1;
                        while end < order.len() {
                            let SceneItem::Stroke(next) = order[end] else {
                                break;
                            };
                            let next = next as usize;
                            let next_slot = plan.ordered_slots()[next];
                            if plan.instance_of(next_slot).is_none()
                                || plan.clip_action(next, next_slot)? != clip
                            {
                                break;
                            }
                            end += 1;
                        }
                        self.flush_batch(
                            line,
                            &mut pass,
                            plan,
                            index..index + end - cursor,
                            clip,
                            &mut report,
                        )?;
                        cursor = end;
                    } else {
                        let encoded = line.encode_slot_depth(
                            &mut pass,
                            plan,
                            index,
                            &self.stages,
                            self.depth_for(cursor)?,
                        )?;
                        report.line_draws += encoded.line_draws;
                        report.curve_draws += encoded.curve_draws;
                        report.dash_draws += encoded.dash_draws;
                        report.legacy_line_draws += encoded.line_draws;
                        report.slots_drawn += u64::from(
                            encoded.line_draws + encoded.curve_draws + encoded.dash_draws > 0,
                        );
                        cursor += 1;
                    }
                }
            }
        }
        report.instanced_upload_bytes = line.instanced_upload_bytes();
        if order.is_empty() {
            report.z_max = 0.0;
            report.z_min = 0.0;
        }
        Ok(report)
    }
}
