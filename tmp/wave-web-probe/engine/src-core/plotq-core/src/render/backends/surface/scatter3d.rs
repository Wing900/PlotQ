//! Experimental scatter presentation using the existing PlotQ surface lifecycle.
use super::{Acquired, PresentOutcome, SurfaceRenderer};
use crate::{
    render::{RenderError, Scatter3dPoint, primitives::scatter3d::ResidentScatter},
    solve::camera3d::{Camera3dRequest, solve_camera3d},
};

#[derive(Default)]
pub(super) struct ScatterState {
    pub(super) active: Option<ResidentScatter>,
    pub(super) pipeline: Option<wgpu::RenderPipeline>,
    history: crate::render::Transfer3dStats,
}

impl SurfaceRenderer<'_> {
    /// Install the experimental resident circle collection for this window.
    pub fn set_scatter3d(
        &mut self,
        points: &[Scatter3dPoint],
        diameter_px: f32,
    ) -> Result<(), RenderError> {
        if self.scatter3d.pipeline.is_none() {
            self.scatter3d.pipeline = Some(
                ResidentScatter::pipeline(&self.device, self.samples, self.config.format)
                    .map_err(RenderError::Scatter3d)?,
            );
        }
        let replacement = ResidentScatter::new(
            &self.device,
            self.scatter3d.pipeline.as_ref().unwrap(),
            points,
            diameter_px,
            true,
        )
        .map_err(RenderError::Scatter3d)?;
        if let Some(old) = self.scatter3d.active.replace(replacement) {
            self.scatter3d.history = self.scatter3d.history + old.stats();
        }
        Ok(())
    }

    /// Patch fixed resident scatter slots transactionally; no buffer/binding recreation.
    /// Slots are storage indices, not owner IDs. Fixed anchor and diameter remain unchanged.
    pub fn update_scatter3d_points(
        &mut self,
        patches: &[(usize, Scatter3dPoint)],
    ) -> Result<(), RenderError> {
        self.scatter3d
            .active
            .as_mut()
            .ok_or_else(|| RenderError::Scatter3d("no scatter installed".into()))?
            .update_points(&self.queue, patches)
            .map_err(RenderError::Scatter3d)
    }

    /// Lifetime scatter uploads and explicit resource creations, including replacements.
    pub fn scatter3d_transfer_stats(&self) -> crate::render::Transfer3dStats {
        self.scatter3d.history + self.scatter3d.active.as_ref().map_or_default(|s| s.stats())
    }

    /// Draw and present one experimental scatter frame without readback.
    /// Equal depths use descending source ID; alpha blends in linear light.
    pub fn draw_scatter3d(
        &mut self,
        request: Camera3dRequest,
    ) -> Result<PresentOutcome, RenderError> {
        self.last_line_stats = None;
        self.last_frame_stats = None;
        if self.suspended {
            return Ok(PresentOutcome::Skipped);
        }
        if self.scatter3d.active.is_none() {
            return Err(RenderError::Scatter3d("no scatter installed".into()));
        }
        let camera = solve_camera3d(request)
            .map_err(|e| RenderError::Scatter3d(format!("camera: {e:?}")))?;
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        let frame = match self.acquire() {
            Acquired::Frame(frame) => frame,
            Acquired::Skipped => {
                self.skipped_frames += 1;
                return Ok(PresentOutcome::Skipped);
            }
            Acquired::Failed(e) => return Err(e),
        };
        let scatter = self.scatter3d.active.as_mut().unwrap();
        scatter
            .prepare(
                &self.queue,
                &camera,
                self.config.width,
                self.config.height,
                None,
            )
            .map_err(RenderError::Scatter3d)?;
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ window scatter"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.multisampled.as_ref().unwrap_or(&view),
                    depth_slice: None,
                    resolve_target: self.multisampled.as_ref().map(|_| &view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            scatter.draw(self.scatter3d.pipeline.as_ref().unwrap(), &mut pass);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(PresentOutcome::Submitted)
    }
}
