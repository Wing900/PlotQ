//! One reusable depth-route execution state: pipelines plus attachments.

use crate::render::line::{DepthStages, LineError, LineFramePlan, LineRenderer, LineTargetInfo};
use crate::render::{RenderError, RenderImage};

use super::targets::DepthTargets;

/// Counters from one ordered MSAA depth frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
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
}

/// Reusable depth-route state owned by one offscreen or surface renderer.
pub(crate) struct DepthRoute {
    stages: DepthStages,
    targets: DepthTargets,
    rank_cap: u32,
}

impl DepthRoute {
    /// Build depth pipelines against an existing line renderer and allocate
    /// the first set of attachments.
    pub(crate) fn new(
        device: &wgpu::Device,
        line: &LineRenderer,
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
        let targets = DepthTargets::new(device, width, height)?;
        Ok(Self {
            stages,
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

    /// Encode one ordered frame into the depth attachments.
    ///
    /// The caller has already prepared the plan and encoded its compute work.
    /// This function begins the color/depth pass and encodes every slot in
    /// painter order. On any encode error the plan's compute marks are aborted
    /// before the error is returned; a successful return still requires the
    /// caller to submit and commit the plan.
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
                label: Some("GX depth ordered pass"),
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
            for draw_index in 0..plan.ordered_slots().len() {
                let depth = self.depth_for(draw_index)?;
                let slot =
                    line.encode_slot_depth(&mut pass, plan, draw_index, &self.stages, depth)?;
                report.line_draws = report.line_draws.saturating_add(slot.line_draws);
                report.curve_draws = report.curve_draws.saturating_add(slot.curve_draws);
                if slot.line_draws + slot.curve_draws + slot.dash_draws > 0 {
                    report.slots_drawn = report.slots_drawn.saturating_add(1);
                }
                report.z_min = report.z_min.min(depth);
                report.z_max = report.z_max.max(depth);
            }
            Ok(())
        })();
        if let Err(error) = encoded {
            line.abort_compute_validated(plan);
            return Err(error);
        }
        Ok(report)
    }

    fn depth_for(&self, rank: usize) -> Result<f32, RenderError> {
        if rank >= self.rank_cap as usize {
            return Err(RenderError::Line(LineError::InvalidConfiguration {
                name: "depth rank",
            }));
        }
        Ok(1.0 - (rank as f32 + 1.0) / self.rank_cap as f32)
    }
}

/// Convert an opaque sRGB8 background to the depth target's encoded clear.
pub(crate) fn encoded_clear([r, g, b, a]: [u8; 4]) -> wgpu::Color {
    wgpu::Color {
        r: f64::from(r) / 255.0,
        g: f64::from(g) / 255.0,
        b: f64::from(b) / 255.0,
        a: f64::from(a) / 255.0,
    }
}
