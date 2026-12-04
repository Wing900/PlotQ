//! One reusable depth-route execution state: pipelines plus attachments.

use crate::draw::clip::ScissorAction;
use crate::render::primitives::stroke::{
    DepthStages, LineError, LineFramePlan, LineRenderer, LineTargetInfo, slot_draws_instanced,
};
use crate::render::{RenderError, RenderImage};

use super::targets::DepthTargets;
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
#[path = "scene.rs"]
mod scene;
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
pub(crate) use scene::SceneEncoding;

/// Counters from one ordered MSAA depth frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DepthFrameReport {
    /// Color render passes encoded by the depth route.
    pub color_passes: u32,
    /// MSAA color resolves encoded by the depth route.
    pub resolves: u32,
    /// Submissions made for the frame by the caller.
    pub submits: u32,
    /// Solid line draws actually encoded.
    pub line_draws: u64,
    /// Curve indirect draws actually encoded.
    pub curve_draws: u64,
    /// Dash indirect draws actually encoded.
    ///
    /// One per dashed line artist: the dash tessellation emits a single
    /// indirect draw covering every body, cap and join triangle of that artist.
    pub dash_draws: u64,
    /// Slots visited in painter order.
    pub slots_total: u64,
    /// Slots that encoded at least one draw.
    pub slots_drawn: u64,
    /// Smallest depth assigned to a slot.
    pub z_min: f32,
    /// Largest depth assigned to a slot.
    pub z_max: f32,
    /// Draw calls planned by prepare, before empty clips.
    pub planned_draws: u64,
    /// Bytes uploaded during this frame's prepare call.
    pub upload_bytes: u64,
    /// Buffers or bind groups created during this frame's prepare call.
    pub buffer_creations: u32,
    /// Call-level compute work encoded before the color pass.
    pub compute_calls: u32,
    /// Bytes reserved by the color, depth and resolve attachments.
    pub target_bytes: u64,
    /// Painter-rank capacity used for this frame.
    pub rank_cap: u32,
    /// Present blit passes encoded after the depth resolve (Surface only).
    pub present_passes: u32,
    /// Instanced short-line draws encoded.
    pub instanced_draws: u64,
    /// Instances covered by those draws.
    pub instanced_instances: u64,
    /// Bytes uploaded for this frame's instance descriptors.
    pub instanced_upload_bytes: u64,
    /// Uniform ranges the per-artist encoder actually read this frame.
    ///
    /// Only an On frame fills this, because it is the frame where a slot can
    /// still fall back to the per-artist encoder. A range here was read after
    /// prepare, so no consumer of it may be skipped in that frame.
    pub consumed_uniforms: Vec<ConsumedUniform>,
    /// Solid line draws the per-artist encoder issued inside an On frame.
    ///
    /// Zero means every slot of an On frame went through an instanced batch.
    /// A non-zero value names slots that still consumed the per-line uniform,
    /// run ids and points, so no per-line preparation can be skipped for them.
    pub legacy_line_draws: u64,
}

/// One uniform range the per-artist encoder read during an On frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsumedUniform {
    /// Uniform buffer the range belongs to.
    pub target: wgpu::Buffer,
    /// Byte offset of the range.
    pub offset: u64,
    /// Bytes the range covers.
    pub len: u64,
    /// Whether this frame wrote the range before encoding it.
    pub written: bool,
    /// Whether the owning line also carries an instance descriptor.
    ///
    /// `true` means the slot qualified for instancing and still drew per
    /// artist, which is the case a skip rule must not assume away.
    pub instanced: bool,
}

/// Reusable depth-route state owned by one offscreen or surface renderer.
pub(crate) struct DepthRoute {
    stages: DepthStages,
    instanced_pipeline: wgpu::RenderPipeline,
    targets: DepthTargets,
    rank_cap: u32,
}

impl DepthRoute {
    /// Build depth pipelines against an existing line renderer and allocate
    /// the first set of attachments.
    pub(crate) fn new(
        device: &wgpu::Device,
        line: &mut LineRenderer,
        width: u32,
        height: u32,
    ) -> Result<Self, RenderError> {
        let stages = line.create_depth_stages(
            device,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Depth32Float,
            wgpu::CompareFunction::Less,
            true,
        )?;
        let instanced_pipeline = line.create_instanced_pipeline(
            device,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Depth32Float,
            wgpu::CompareFunction::Less,
            true,
        )?;
        let targets = DepthTargets::new(device, width, height)?;
        Ok(Self {
            stages,
            instanced_pipeline,
            targets,
            rank_cap: super::RANK_CAP,
        })
    }

    /// Recreate attachments at a new size. Pipelines and the device survive.
    pub(crate) fn resize(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        self.targets = DepthTargets::new(device, width, height)?;
        Ok(())
    }

    /// Resolved color view, used by the Surface present bridge.
    pub(crate) fn resolved_view(&self) -> &wgpu::TextureView {
        &self.targets.color_resolved_view
    }

    /// Explicit diagnostic copy of the resolved target.
    pub(crate) fn readback(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<RenderImage, RenderError> {
        self.targets.readback(device, queue)
    }

    /// Explicit copy of the resolved target converted to straight RGBA8.
    ///
    /// The resolve holds sRGB-encoded **premultiplied** bytes, and the
    /// conversion is [`super::targets::demultiply_stored`], which divides the
    /// encoded channels by alpha once. That division is the correct and only
    /// inverse for this target; callers must not demultiply a second time.
    /// Use [`crate::render::core::target::ExportMode::for_representation`] to choose
    /// the export boundary's mode from the contract.
    pub(crate) fn readback_straight(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<RenderImage, RenderError> {
        let stored = self.targets.readback(device, queue)?;
        Ok(RenderImage {
            width: stored.width,
            height: stored.height,
            rgba: super::targets::demultiply_stored(&stored.rgba),
        })
    }

    /// Install the depth dash stage if prepare has created the dash pipelines.
    ///
    /// The depth route is built before any frame is prepared, so a renderer
    /// that has not yet seen a dash request owns no dash pipelines and the
    /// route starts without a dash stage. This runs after prepare and before
    /// encode, once the first dash request has installed them.
    ///
    /// # Errors
    ///
    /// [] when the depth dash pipeline cannot be created.
    pub(crate) fn ensure_dash_stage(
        &mut self,
        device: &wgpu::Device,
        line: &LineRenderer,
    ) -> Result<(), RenderError> {
        line.ensure_depth_dash_stage(
            device,
            &mut self.stages,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Depth32Float,
            wgpu::CompareFunction::Less,
            true,
        )?;
        Ok(())
    }

    /// Encode one ordered frame into the depth attachments.
    ///
    /// The caller has already prepared the plan and encoded its compute work.
    /// This function begins the color/depth pass and encodes every slot in
    /// painter order. It submits nothing, commits nothing and aborts nothing:
    /// the caller owns the encoder, the submit, the commit and the abort, so a
    /// frame coordinator stays the single owner of the frame transaction. An
    /// encode error is returned to that coordinator.
    pub(crate) fn encode(
        &mut self,
        line: &mut LineRenderer,
        encoder: &mut wgpu::CommandEncoder,
        plan: &LineFramePlan,
        clear: wgpu::Color,
    ) -> Result<DepthFrameReport, RenderError> {
        let target = plan.target();
        let expected = LineTargetInfo {
            width: self.targets.width,
            height: self.targets.height,
            sample_count: 4,
        };
        if target != expected {
            return Err(RenderError::Line(LineError::InvalidConfiguration {
                name: "depth target",
            }));
        }
        let stats = plan.stats();
        let mut report = DepthFrameReport {
            color_passes: 1,
            resolves: 1,
            submits: 1,
            planned_draws: u64::from(stats.draw_calls),
            upload_bytes: stats
                .point_upload_bytes
                .saturating_add(stats.run_id_upload_bytes)
                .saturating_add(stats.uniform_upload_bytes)
                .saturating_add(stats.dash_upload_bytes)
                .saturating_add(stats.curve_command_upload_bytes)
                .saturating_add(stats.curve_bound_upload_bytes)
                .saturating_add(stats.curve_cap_upload_bytes),
            buffer_creations: stats.buffer_creations,
            target_bytes: self.targets.bytes(),
            rank_cap: self.rank_cap,
            z_min: f32::INFINITY,
            z_max: f32::NEG_INFINITY,
            ..DepthFrameReport::default()
        };
        report.slots_total = plan.ordered_slots().len() as u64;
        let encoded = (|| -> Result<(), RenderError> {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ depth ordered pass"),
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
            if slot_draws_instanced(plan.instancing(), plan.has_instances(), true) {
                self.encode_ordered_instanced(line, &mut pass, plan, &mut report)?;
            } else {
                for draw_index in 0..plan.ordered_slots().len() {
                    let depth = self.depth_for(draw_index)?;
                    let slot =
                        line.encode_slot_depth(&mut pass, plan, draw_index, &self.stages, depth)?;
                    report.line_draws = report.line_draws.saturating_add(slot.line_draws);
                    report.curve_draws = report.curve_draws.saturating_add(slot.curve_draws);
                    report.dash_draws = report.dash_draws.saturating_add(slot.dash_draws);
                    if slot.line_draws + slot.curve_draws + slot.dash_draws > 0 {
                        report.slots_drawn = report.slots_drawn.saturating_add(1);
                    }
                    report.z_min = report.z_min.min(depth);
                    report.z_max = report.z_max.max(depth);
                }
            }
            Ok(())
        })();
        encoded?;
        Ok(report)
    }

    /// Encode the painter order with instanced batches for qualifying short
    /// lines and the per-artist depth path for everything else.
    ///
    /// A batch is a maximal run of adjacent instanced slots sharing one scissor
    /// action. Every legacy slot flushes the open batch first, so no batch ever
    /// spans an artist it cannot draw.
    fn encode_ordered_instanced(
        &self,
        line: &LineRenderer,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        report: &mut DepthFrameReport,
    ) -> Result<(), RenderError> {
        let slots = plan.ordered_slots();
        let mut open: Option<(usize, ScissorAction)> = None;
        let mut legacy_drawn = 0_u64;
        let mut consumed: Vec<ConsumedUniform> = Vec::new();
        for (draw_index, &slot) in slots.iter().enumerate() {
            if plan.instance_of(slot).is_some() {
                let action = plan.clip_action(draw_index, slot)?;
                match open {
                    Some((_, open_action)) if open_action == action => {}
                    Some((start, open_action)) => {
                        self.flush_batch(line, pass, plan, start..draw_index, open_action, report)?;
                        open = Some((draw_index, action));
                    }
                    None => open = Some((draw_index, action)),
                }
                continue;
            }
            if let Some((start, action)) = open.take() {
                self.flush_batch(line, pass, plan, start..draw_index, action, report)?;
            }
            let depth = self.depth_for(draw_index)?;
            let encoded = line.encode_slot_depth(pass, plan, draw_index, &self.stages, depth)?;
            if encoded.line_draws > 0
                && let Some(range) = plan.uniform_span(draw_index)
            {
                consumed.push(ConsumedUniform {
                    target: range.target.clone(),
                    offset: range.span.offset,
                    len: range.span.len,
                    written: range.span.written,
                    instanced: plan.instance_of(slot).is_some(),
                });
            }
            legacy_drawn = legacy_drawn.saturating_add(encoded.line_draws);
            report.line_draws = report.line_draws.saturating_add(encoded.line_draws);
            report.curve_draws = report.curve_draws.saturating_add(encoded.curve_draws);
            report.dash_draws = report.dash_draws.saturating_add(encoded.dash_draws);
            if encoded.line_draws + encoded.curve_draws + encoded.dash_draws > 0 {
                report.slots_drawn = report.slots_drawn.saturating_add(1);
            }
            report.z_min = report.z_min.min(depth);
            report.z_max = report.z_max.max(depth);
        }
        if let Some((start, action)) = open.take() {
            self.flush_batch(line, pass, plan, start..slots.len(), action, report)?;
        }
        report.instanced_upload_bytes = line.instanced_upload_bytes();
        report.legacy_line_draws = legacy_drawn;
        report.consumed_uniforms = consumed;
        Ok(())
    }

    /// Encode one instanced batch over `start..end` in painter order.
    ///
    /// The viewport depth range is reset to `[0, 1]` because the per-artist path
    /// leaves it at the constant depth of the slot it drew; an instanced batch
    /// derives its depth from the descriptor, so it needs the full range.
    fn flush_batch(
        &self,
        line: &LineRenderer,
        pass: &mut wgpu::RenderPass<'_>,
        plan: &LineFramePlan,
        range: std::ops::Range<usize>,
        action: ScissorAction,
        report: &mut DepthFrameReport,
    ) -> Result<(), RenderError> {
        let (start, end) = (range.start, range.end);
        if end <= start {
            return Ok(());
        }
        let ScissorAction::Set(rect) = action else {
            return Ok(());
        };
        let target = plan.target();
        pass.set_viewport(
            0.0,
            0.0,
            target.width as f32,
            target.height as f32,
            0.0,
            1.0,
        );
        let (x, y, width, height) = rect.as_wgpu_tuple();
        pass.set_scissor_rect(x, y, width, height);
        let slots = plan.ordered_slots();
        let first_instance = plan.instance_of(slots[start]).ok_or(RenderError::Line(
            LineError::InvalidConfiguration {
                name: "instanced slot",
            },
        ))?;
        let count = u32::try_from(end - start).map_err(|_| {
            RenderError::Line(LineError::InvalidConfiguration {
                name: "instanced batch",
            })
        })?;
        let bind_group = line.instanced_bind_group().ok_or(RenderError::Line(
            LineError::InvalidConfiguration {
                name: "instanced bind group",
            },
        ))?;
        line.encode_instanced_batch(
            pass,
            first_instance,
            count,
            &self.instanced_pipeline,
            bind_group,
        )?;
        report.instanced_draws = report.instanced_draws.saturating_add(1);
        report.instanced_instances = report.instanced_instances.saturating_add(u64::from(count));
        report.line_draws = report.line_draws.saturating_add(1);
        report.slots_drawn = report.slots_drawn.saturating_add(u64::from(count));
        // Depth decreases with rank, so the last slot is the nearest.
        report.z_min = report.z_min.min(self.depth_for(end - 1)?);
        report.z_max = report.z_max.max(self.depth_for(start)?);
        Ok(())
    }

    /// Constant depth of one painter rank.
    ///
    /// Depth decreases with rank, so the last slot is the nearest. A primitive
    /// that draws in the same pass reads its depth from here instead of
    /// inventing a second ordering rule.
    pub(crate) fn depth_for(&self, rank: usize) -> Result<f32, RenderError> {
        if rank >= self.rank_cap as usize {
            return Err(RenderError::Line(LineError::InvalidConfiguration {
                name: "depth rank",
            }));
        }
        Ok(1.0 - (rank as f32 + 1.0) / self.rank_cap as f32)
    }
}

/// Convert a straight sRGB8 background to the depth target's encoded clear.
///
/// The clear value is the authored straight background scaled by its own alpha.
/// For an opaque background this is the identity, which is why the same formula
/// serves every opaque frame and leaves it byte-identical. A fully transparent
/// background clears to zero, which keeps the MSAA resolve's division defined
/// under either representation.
#[cfg(test)]
mod tests {
    use crate::render::core::target::encoded_clear;

    #[test]
    fn opaque_background_clear_is_the_straight_value() {
        let clear = encoded_clear([255, 128, 0, 255]);
        assert!((clear.r - 1.0).abs() < 1e-9);
        assert!((clear.g - 128.0 / 255.0).abs() < 1e-9);
        assert!((clear.b - 0.0).abs() < 1e-9);
        assert!((clear.a - 1.0).abs() < 1e-9);
    }

    #[test]
    fn transparent_background_clear_is_zero() {
        let clear = encoded_clear([255, 128, 0, 0]);
        assert_eq!(clear.r, 0.0);
        assert_eq!(clear.g, 0.0);
        assert_eq!(clear.b, 0.0);
        assert_eq!(clear.a, 0.0);
    }

    #[test]
    fn partial_background_clear_is_premultiplied() {
        let clear = encoded_clear([200, 100, 50, 128]);
        let alpha = 128.0 / 255.0;
        assert!((clear.r - 200.0 / 255.0 * alpha).abs() < 1e-12);
        assert!((clear.g - 100.0 / 255.0 * alpha).abs() < 1e-12);
        assert!((clear.b - 50.0 / 255.0 * alpha).abs() < 1e-12);
        assert!((clear.a - alpha).abs() < 1e-12);
    }
}
