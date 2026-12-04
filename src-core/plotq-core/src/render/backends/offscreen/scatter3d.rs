//! Experimental single-collection scatter frame entry.
use crate::{
    render::{
        OffscreenRenderer, RenderError, Scatter3dPoint, primitives::scatter3d::ResidentScatter,
    },
    solve::camera3d::{Camera3dRequest, solve_camera3d},
};

#[derive(Default)]
pub(super) struct ScatterState {
    pub(super) pipeline: Option<wgpu::RenderPipeline>,
    encoded_pipeline: Option<wgpu::RenderPipeline>,
    encoded_view: Option<wgpu::TextureView>,
    pub(super) blend: Scatter3dBlend,
    pub(super) active: Option<ResidentScatter>,
    history: crate::render::Transfer3dStats,
}

/// Color space for offscreen scatter source-over blending.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scatter3dBlend {
    /// Decode sRGB colors before blending, then encode the result.
    #[default]
    LinearLight,
    /// Blend sRGB channel values directly, in the style of Agg.
    /// Supported on single-sample scatter frames only.
    EncodedSrgb,
}

/// Upload receipt for a successfully submitted scatter frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scatter3dFrameReceipt {
    /// Geometry bytes uploaded during the frame. Geometry is installed separately.
    pub geometry_upload_bytes: u64,
    /// Index bytes uploaded; zero on a depth-order cache hit.
    pub index_upload_bytes: u64,
    /// Bytes written to the frame uniform.
    pub camera_upload_bytes: u64,
}

impl OffscreenRenderer {
    /// Install one resident scatter collection with a uniform circle diameter in pixels.
    /// A rejected replacement leaves the active collection unchanged.
    pub fn set_scatter3d(
        &mut self,
        points: &[Scatter3dPoint],
        diameter_px: f32,
    ) -> Result<(), RenderError> {
        self.set_scatter3d_with_blend(points, diameter_px, Scatter3dBlend::LinearLight)
    }

    /// Install a collection with an explicit blend color space. Rejected
    /// replacements preserve the previous collection and its blend mode.
    pub fn set_scatter3d_with_blend(
        &mut self,
        points: &[Scatter3dPoint],
        diameter_px: f32,
        blend: Scatter3dBlend,
    ) -> Result<(), RenderError> {
        let linear = blend == Scatter3dBlend::LinearLight;
        if !linear && self.info.sample_count != 1 {
            return Err(RenderError::Scatter3d(
                "encoded sRGB scatter requires single sampling".into(),
            ));
        }
        let format = if linear {
            crate::render::TARGET_FORMAT
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let slot = if linear {
            &mut self.scatter3d.pipeline
        } else {
            &mut self.scatter3d.encoded_pipeline
        };
        if slot.is_none() {
            *slot = Some(
                ResidentScatter::pipeline(&self.device, self.info.sample_count, format)
                    .map_err(RenderError::Scatter3d)?,
            );
        }
        let replacement = ResidentScatter::new(
            &self.device,
            slot.as_ref().unwrap(),
            points,
            diameter_px,
            true,
        )
        .map_err(RenderError::Scatter3d)?;
        if !linear && self.scatter3d.encoded_view.is_none() {
            self.scatter3d.encoded_view =
                Some(self.resolved.create_view(&wgpu::TextureViewDescriptor {
                    format: Some(format),
                    ..Default::default()
                }));
        }
        if let Some(old) = self.scatter3d.active.replace(replacement) {
            self.scatter3d.history = self.scatter3d.history + old.stats();
        }
        self.scatter3d.blend = blend;
        Ok(())
    }

    /// Patch fixed resident slots transactionally, preserving anchor/diameter/blend.
    /// Slots are storage indices, not stable owner IDs. Changed positions invalidate sort.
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

    /// Lifetime scatter API payloads and creations, including retired collections.
    pub fn scatter3d_transfer_stats(&self) -> crate::render::Transfer3dStats {
        self.scatter3d.history
            + self
                .scatter3d
                .active
                .as_ref()
                .map_or(Default::default(), |s| s.stats())
    }

    /// Remove the collection without changing the last rendered image or counters.
    pub fn remove_scatter3d(&mut self) -> bool {
        if let Some(old) = self.scatter3d.active.take() {
            self.scatter3d.history = self.scatter3d.history + old.stats();
            true
        } else {
            false
        }
    }

    /// Draw one experimental scatter frame. Projection uses fixed ±0.125
    /// bounds. Equal f64 keys use descending source ID, which differs from
    /// general NumPy ties. Alpha follows the installed blend mode; depthshade,
    /// Matplotlib mask/clip semantics and mixed frames are out of scope.
    pub fn draw_scatter3d(
        &mut self,
        request: Camera3dRequest,
    ) -> Result<Scatter3dFrameReceipt, RenderError> {
        self.draw_scatter3d_body(request, None)
    }

    /// Replay a full source-index permutation for one orthographic frame.
    /// Indices are in draw order (first drawn to last drawn); all source IDs
    /// must occur exactly once. Identical replays reuse the GPU index buffer.
    /// Caller owns reference sorting; no NumPy tie or blend parity is implied.
    pub fn draw_scatter3d_ordered(
        &mut self,
        request: Camera3dRequest,
        order: &[u32],
    ) -> Result<Scatter3dFrameReceipt, RenderError> {
        if !matches!(
            request.projection,
            crate::solve::camera3d::Projection3d::Orthographic
        ) {
            return Err(RenderError::Scatter3d(
                "explicit order requires orthographic projection".into(),
            ));
        }
        self.draw_scatter3d_body(request, Some(order))
    }

    fn draw_scatter3d_body(
        &mut self,
        request: Camera3dRequest,
        order: Option<&[u32]>,
    ) -> Result<Scatter3dFrameReceipt, RenderError> {
        let scatter = self
            .scatter3d
            .active
            .as_mut()
            .ok_or_else(|| RenderError::Scatter3d("no scatter installed".into()))?;
        let camera = solve_camera3d(request)
            .map_err(|e| RenderError::Scatter3d(format!("camera: {e:?}")))?;
        let changed = scatter
            .prepare(&self.queue, &camera, self.width, self.height, order)
            .map_err(RenderError::Scatter3d)?;
        let encoded = self.scatter3d.blend == Scatter3dBlend::EncodedSrgb;
        let (pipeline, target, background) = if encoded {
            let [r, g, b, a] = self.background_srgb8.map(|v| f64::from(v) / 255.0);
            (
                &self.scatter3d.encoded_pipeline,
                self.scatter3d.encoded_view.as_ref().unwrap(),
                wgpu::Color { r, g, b, a },
            )
        } else {
            (
                &self.scatter3d.pipeline,
                &self.resolved_view,
                self.background,
            )
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let resolve = self.multisampled.as_ref().map(|_| &self.resolved_view);
            let view = self.multisampled.as_ref().unwrap_or(target);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ offscreen 3D scatter"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            scatter.draw(pipeline.as_ref().unwrap(), &mut pass);
        }
        self.last_draw_submission = Some(self.queue.submit([encoder.finish()]));
        self.last_line_stats = None;
        self.last_frame_stats = None;
        self.last_draw_cpu = None;
        Ok(Scatter3dFrameReceipt {
            geometry_upload_bytes: 0,
            index_upload_bytes: if changed {
                u64::from(scatter.len()) * 4
            } else {
                0
            },
            camera_upload_bytes: 80,
        })
    }
}
