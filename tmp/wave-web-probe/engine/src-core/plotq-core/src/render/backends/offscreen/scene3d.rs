//! One native frame: opaque depth-tested mesh, then line and scatter overlays.
use crate::{
    render::{
        Mesh3dVertex, OffscreenRenderer, RenderError, Scatter3dBlend,
        primitives::mesh3d::{DEPTH_FORMAT, ResidentMesh},
    },
    solve::camera3d::{Camera3dRequest, solve_camera3d},
};

#[derive(Default)]
pub(super) struct MeshState {
    pipeline: Option<wgpu::RenderPipeline>,
    depth: Option<wgpu::TextureView>,
    active: Option<ResidentMesh>,
}

/// Uploads performed when drawing a resident 3D scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scene3dFrameReceipt {
    /// Source geometry bytes uploaded during this draw.
    pub geometry_upload_bytes: u64,
    /// Scatter ordering bytes uploaded during this draw.
    pub index_upload_bytes: u64,
    /// Sum of per-primitive camera uniform writes.
    pub camera_upload_bytes: u64,
}

impl OffscreenRenderer {
    /// Install one opaque indexed triangle mesh. An invalid replacement preserves the mesh.
    pub fn set_mesh3d(
        &mut self,
        vertices: &[Mesh3dVertex],
        indices: &[u32],
    ) -> Result<(), RenderError> {
        if self.mesh3d.pipeline.is_none() {
            self.mesh3d.pipeline = Some(
                ResidentMesh::pipeline(
                    &self.device,
                    self.info.sample_count,
                    crate::render::TARGET_FORMAT,
                )
                .map_err(RenderError::Mesh3d)?,
            );
        }
        let mesh = ResidentMesh::new(
            &self.device,
            self.mesh3d.pipeline.as_ref().unwrap(),
            vertices,
            indices,
        )
        .map_err(RenderError::Mesh3d)?;
        if self.mesh3d.depth.is_none() {
            self.mesh3d.depth = Some(
                self.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("PlotQ native mesh depth"),
                        size: wgpu::Extent3d {
                            width: self.width,
                            height: self.height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: self.info.sample_count,
                        dimension: wgpu::TextureDimension::D2,
                        format: DEPTH_FORMAT,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default()),
            );
        }
        self.mesh3d.active = Some(mesh);
        Ok(())
    }

    /// Remove the resident mesh without submitting a frame.
    pub fn remove_mesh3d(&mut self) -> bool {
        self.mesh3d.active.take().is_some()
    }

    /// Draw the active mesh, then axes, line and linear-light scatter. Overlays
    /// intentionally ignore mesh depth. Orthographic mesh depth spans the
    /// camera data box; use limits containing the geometry.
    pub fn draw_scene3d(
        &mut self,
        request: Camera3dRequest,
    ) -> Result<Scene3dFrameReceipt, RenderError> {
        self.draw_scene3d_body(
            request,
            #[cfg(feature = "gpu-text")]
            None,
        )
    }

    /// Draw the resident scene and place the three shaped titles at the
    /// visible axis endpoints. Call `init_text` before using this entry.
    #[cfg(feature = "gpu-text")]
    pub fn draw_scene3d_with_labels(
        &mut self,
        request: Camera3dRequest,
        service: &mut crate::text::TextService,
        titles: &[std::sync::Arc<crate::text::ShapedText>; 3],
        color: [u8; 4],
    ) -> Result<Scene3dFrameReceipt, RenderError> {
        use crate::render::primitives::text::TextAreaSpec;
        let specs: Vec<_> = self
            .axis3d_labels(request)?
            .into_iter()
            .map(|label| {
                let i = match label.axis {
                    'X' => 0,
                    'Y' => 1,
                    _ => 2,
                };
                TextAreaSpec::from_top_left(
                    titles[i].clone(),
                    f64::from(label.pixel[0]) + 4.,
                    f64::from(self.height) - f64::from(label.pixel[1]),
                    self.height,
                    color,
                )
            })
            .collect();
        let mut overlay = if specs.is_empty() {
            None
        } else {
            Some(self.prepare_text(service, &specs)?)
        };
        self.draw_scene3d_body(request, overlay.as_mut())
    }

    fn draw_scene3d_body(
        &mut self,
        request: Camera3dRequest,
        #[cfg(feature = "gpu-text")] text: Option<
            &mut crate::render::primitives::text::TextOverlay,
        >,
    ) -> Result<Scene3dFrameReceipt, RenderError> {
        let mesh = self.mesh3d.active.as_ref();
        let line = self.line3d.active.as_ref();
        let mut scatter = self.scatter3d.active.as_mut();
        let axes = self.axes3d.as_ref().map(|axes| &axes.stroke);
        let strokes = || axes.into_iter().chain(line);
        let overlays = axes.is_some() || line.is_some() || scatter.is_some();
        if mesh.is_none() && !overlays {
            return Err(RenderError::Mesh3d("empty native 3D scene".into()));
        }
        if scatter.is_some() && self.scatter3d.blend != Scatter3dBlend::LinearLight {
            return Err(RenderError::Scatter3d(
                "native scene requires linear-light scatter".into(),
            ));
        }
        let camera =
            solve_camera3d(request).map_err(|e| RenderError::Mesh3d(format!("camera: {e:?}")))?;
        if let Some(mesh) = mesh {
            mesh.prepare(&self.queue, &camera, request)
                .map_err(RenderError::Mesh3d)?;
        }
        for (source, _) in strokes() {
            source
                .write_camera(&self.queue, &camera, 1e-5)
                .map_err(|e| RenderError::Line3d(format!("camera uniform: {e:?}")))?;
        }
        let mut index_upload_bytes = 0;
        if let Some(scatter) = scatter.as_deref_mut() {
            if scatter
                .prepare(&self.queue, &camera, self.width, self.height, None)
                .map_err(RenderError::Scatter3d)?
            {
                index_upload_bytes = u64::from(scatter.len()) * 4;
            }
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for (source, draw) in strokes() {
            source.encode(&self.line3d.pipelines.as_ref().unwrap().0, &mut encoder);
            draw.encode_compaction(&mut encoder);
        }
        let target = self.multisampled.as_ref().unwrap_or(&self.resolved_view);
        let resolve = self.multisampled.as_ref().map(|_| &self.resolved_view);
        if let Some(mesh) = mesh {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ 3D opaque mesh"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: if overlays { None } else { resolve },
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: self.mesh3d.depth.as_ref().unwrap(),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            mesh.draw(self.mesh3d.pipeline.as_ref().unwrap(), &mut pass);
        }
        if overlays {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ 3D overlays"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: if mesh.is_some() {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(self.background)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            for (_, draw) in strokes() {
                draw.draw(&mut pass);
            }
            if let Some(scatter) = scatter.as_ref() {
                scatter.draw(self.scatter3d.pipeline.as_ref().unwrap(), &mut pass);
            }
        }
        let camera_upload_bytes = 80
            * (u64::from(mesh.is_some())
                + u64::from(line.is_some())
                + u64::from(axes.is_some())
                + u64::from(scatter.is_some()));
        #[cfg(feature = "gpu-text")]
        if let Some(text) = text {
            self.encode_text_overlay_into(text, &mut encoder)?;
        }
        self.last_draw_submission = Some(self.queue.submit([encoder.finish()]));
        self.last_frame_stats = None;
        self.last_line_stats = None;
        self.last_draw_cpu = None;
        Ok(Scene3dFrameReceipt {
            geometry_upload_bytes: 0,
            index_upload_bytes,
            camera_upload_bytes,
        })
    }
}
