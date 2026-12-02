//! Mesh / foreground / text encoding and single-submit presentation.
use super::*;

impl OffscreenRenderer {
    /// Submit mesh depth pass, foreground lines/circles, text and presentation once.
    /// A temporarily unavailable surface returns None, without publishing changes.
    pub fn draw_managed_scene3d(
        &mut self,
        scene: &mut Scene3d,
        frame: Scene3dFrame<'_>,
        service: &mut TextService,
        mut surface: Option<&mut FigureSurface>,
    ) -> Result<Option<Scene3dReceipt>, RenderError> {
        self.poll_text_submission_room(!frame.labels.is_empty())?;
        let camera = solve_camera3d(frame.camera)
            .and_then(|c| c.with_projected_bounds(frame.bounds))
            .map_err(|e| error(format!("camera: {e:?}")))?;
        let texture = if let Some(output) = surface.as_mut() {
            let Some(texture) = output.acquire(self)? else {
                return Ok(None);
            };
            Some(texture)
        } else {
            None
        };
        let [x, y, width, height] = frame.clip;
        if width == 0
            || height == 0
            || x.checked_add(width).is_none_or(|v| v > self.width)
            || y.checked_add(height).is_none_or(|v| v > self.height)
        {
            return Err(error("invalid scene scissor"));
        }
        let delta = scene.stage(self, frame.changes, frame.active)?;
        let mut receipt = Scene3dReceipt {
            geometry_upload_bytes: delta.bytes,
            object_count: scene.objects.len(),
            ..Default::default()
        };
        let has_text = !frame.labels.is_empty();
        let result = (|| {
            for object in scene.objects.values_mut() {
                match object {
                    Object::Line { source, .. } => source
                        .write_camera(&self.queue, &camera, 1e-5)
                        .map_err(|e| error(format!("{e:?}")))?,
                    Object::Mesh(mesh) => mesh
                        .prepare(&self.queue, &camera, frame.camera)
                        .map_err(error)?,
                    Object::Scatter(scatter) => {
                        if scatter
                            .prepare(&self.queue, &camera, self.width, self.height, None)
                            .map_err(error)?
                        {
                            receipt.index_upload_bytes += u64::from(scatter.len()) * 4;
                        }
                    }
                }
                receipt.camera_upload_bytes += 80;
            }
            if has_text {
                self.prepare_resident_text(service, frame.labels)
                    .map_err(error)?;
            }
            let mut encoder = self.device.create_command_encoder(&Default::default());
            for object in scene.objects.values() {
                if let Object::Line { source, draw, .. } = object {
                    source.encode(&scene.projection, &mut encoder);
                    draw.encode_compaction(&mut encoder);
                }
            }
            let target = self.multisampled.as_ref().unwrap_or(&self.resolved_view);
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("GX managed scene opaque meshes"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(self.background),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &scene.depth,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_scissor_rect(x, y, width, height);
                for id in frame.active {
                    if let Object::Mesh(mesh) = &scene.objects[id] {
                        mesh.draw(&scene.mesh, &mut pass);
                    }
                }
            }
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("GX managed scene foreground"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: self.multisampled.as_ref().map(|_| &self.resolved_view),
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_scissor_rect(x, y, width, height);
                for id in frame.active {
                    match &scene.objects[id] {
                        Object::Line { draw, .. } => draw.draw(&mut pass),
                        Object::Scatter(scatter) => scatter.draw(&scene.scatter, &mut pass),
                        Object::Mesh(_) => {}
                    }
                }
            }
            if has_text
                && matches!(
                    self.encode_resident_frame(&mut encoder),
                    FlushOutcome::Parked(_)
                )
            {
                return Err(RenderError::FrameBusy);
            }
            if let (Some(output), Some(texture)) = (surface.as_ref(), texture.as_ref()) {
                output.encode(&mut encoder, texture)?;
            }
            self.last_draw_submission = Some(self.queue.submit([encoder.finish()]));
            self.readback_needs_frame = false;
            self.last_draw_cpu = None;
            self.last_line_stats = None;
            self.last_frame_stats = None;
            if has_text {
                if let Some(text) = self.resident_text.as_mut() {
                    text.note_submitted();
                }
                if !self.finish_resident_text().published {
                    return Err(error("scene text did not publish"));
                }
            }
            if let Some(texture) = texture {
                self.queue.present(texture);
            }
            Ok(Some(receipt))
        })();
        if result.is_err() && has_text {
            self.abort_resident_text();
        }
        if result.is_err() {
            scene.size = delta.previous_size;
            for id in delta.replaced {
                scene.objects.remove(&id);
            }
            scene.objects.extend(delta.previous);
        }
        result
    }
}
