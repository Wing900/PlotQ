//! Offscreen frame entry for one resident opaque 3D polyline.

use crate::{
    render::{
        OffscreenRenderer, RenderError, TARGET_FORMAT,
        primitives::stroke::{
            LineTargetInfo,
            projected3d::{MAX_EDGES, ProjectedStroke3d, Stroke3dPipeline, Stroke3dStyle},
        },
        projection3d::{ProjectionPipeline, ResidentSegments},
    },
    solve::camera3d::{Camera3dRequest, solve_camera3d},
};

#[derive(Default)]
pub(super) struct Line3dState {
    pub(super) pipelines: Option<(ProjectionPipeline, Stroke3dPipeline)>,
    pub(super) active: Option<(ResidentSegments, ProjectedStroke3d)>,
}

/// Work submitted by an offscreen 3D line frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line3dFrameReceipt {
    /// Total requested resident buffers, excluding target and driver overhead.
    pub resident_buffer_bytes: u64,
    /// Source geometry bytes uploaded by this draw (setup happens separately).
    pub geometry_upload_bytes: u64,
    /// Camera uniform bytes uploaded by this draw.
    pub camera_upload_bytes: u64,
}

impl OffscreenRenderer {
    /// Replace the resident line transactionally. Call once per data/style
    /// revision, not on rotation. A rejected replacement keeps the old line.
    pub fn set_line3d(
        &mut self,
        points: &[[f64; 3]],
        style: Stroke3dStyle,
    ) -> Result<(), RenderError> {
        self.line3d.active = Some(self.build_stroke3d(points, style)?);
        Ok(())
    }

    pub(super) fn build_stroke3d(
        &mut self,
        points: &[[f64; 3]],
        style: Stroke3dStyle,
    ) -> Result<(ResidentSegments, ProjectedStroke3d), RenderError> {
        if !(2..=MAX_EDGES as usize + 1).contains(&points.len()) {
            return Err(RenderError::Line3d(format!(
                "expected 2..={} points",
                MAX_EDGES + 1
            )));
        }
        if self.line3d.pipelines.is_none() {
            let projection = ProjectionPipeline::new(&self.device)
                .map_err(|e| RenderError::Line3d(format!("projection pipeline: {e:?}")))?;
            let stroke =
                Stroke3dPipeline::new(&self.device, TARGET_FORMAT, self.info.sample_count)?;
            self.line3d.pipelines = Some((projection, stroke));
        }
        let (projection, stroke) = self
            .line3d
            .pipelines
            .as_ref()
            .expect("initialized pipelines");
        let source = ResidentSegments::new(&self.device, projection, points)
            .map_err(|e| RenderError::Line3d(format!("points: {e:?}")))?;
        let draw = ProjectedStroke3d::new(
            &self.device,
            stroke,
            &source,
            LineTargetInfo {
                width: self.width,
                height: self.height,
                sample_count: self.info.sample_count,
            },
            style,
        )?;
        Ok((source, draw))
    }

    /// Release the resident geometry and scratch. The last image is unchanged.
    pub fn remove_line3d(&mut self) -> bool {
        self.line3d.active.take().is_some()
    }

    /// Submit one camera-only frame to the shared target with one clear and
    /// optional MSAA resolve. Use `wait_for_last_draw` or explicit `readback`
    /// separately. A missing active line returns an error without submitting.
    pub fn draw_line3d(
        &mut self,
        request: Camera3dRequest,
        min_w: f32,
    ) -> Result<Line3dFrameReceipt, RenderError> {
        self.draw_line3d_body(request, min_w, false)
    }

    /// Test-only 4k control: submit legacy scan and direct draws using the same target.
    #[cfg(feature = "test-hooks")]
    pub fn draw_line3d_direct_probe(
        &mut self,
        request: Camera3dRequest,
        min_w: f32,
    ) -> Result<Line3dFrameReceipt, RenderError> {
        self.draw_line3d_body(request, min_w, true)
    }

    fn draw_line3d_body(
        &mut self,
        request: Camera3dRequest,
        min_w: f32,
        #[cfg_attr(not(feature = "test-hooks"), allow(unused_variables))] direct: bool,
    ) -> Result<Line3dFrameReceipt, RenderError> {
        let (source, draw) = self
            .line3d
            .active
            .as_ref()
            .ok_or_else(|| RenderError::Line3d("no resident line".into()))?;
        #[cfg(feature = "test-hooks")]
        if direct && !draw.supports_direct_probe() {
            return Err(RenderError::Line3d(
                "direct probe supports at most 4096 edges".into(),
            ));
        }
        let (projection, _) = self
            .line3d
            .pipelines
            .as_ref()
            .expect("active line has pipelines");
        let camera =
            solve_camera3d(request).map_err(|e| RenderError::Line3d(format!("camera: {e:?}")))?;
        source
            .write_camera(&self.queue, &camera, min_w)
            .map_err(|e| RenderError::Line3d(format!("camera uniform: {e:?}")))?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX offscreen 3D line"),
            });
        source.encode(projection, &mut encoder);
        #[cfg(feature = "test-hooks")]
        if direct {
            draw.encode_direct_probe(&mut encoder);
        } else {
            draw.encode_compaction(&mut encoder);
        }
        #[cfg(not(feature = "test-hooks"))]
        draw.encode_compaction(&mut encoder);
        {
            let (view, resolve_target) = self
                .multisampled
                .as_ref()
                .map_or((&self.resolved_view, None), |msaa| {
                    (msaa, Some(&self.resolved_view))
                });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GX 3D line frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            #[cfg(feature = "test-hooks")]
            if direct {
                draw.draw_direct_probe(&mut pass);
            } else {
                draw.draw(&mut pass);
            }
            #[cfg(not(feature = "test-hooks"))]
            draw.draw(&mut pass);
        }
        self.last_draw_submission = Some(self.queue.submit([encoder.finish()]));
        self.last_line_stats = None;
        self.last_frame_stats = None;
        self.last_draw_cpu = None;
        Ok(Line3dFrameReceipt {
            resident_buffer_bytes: source.buffer_bytes() + draw.buffer_bytes(),
            geometry_upload_bytes: 0,
            camera_upload_bytes: 80,
        })
    }
}
