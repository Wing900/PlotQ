//! Reversible native view preparation and encoding; no submit or presentation.
use std::collections::HashSet;

use super::{CameraStamp, Object, Scene3dReceipt, Scene3dView, SceneDelta, error};
use crate::draw::clip::ScissorAction;
use crate::render::chart::figure::{FigureFrame, FigurePrimitive};
use crate::render::core::memory::upload::{FrameToken, FrameUploads};
use crate::render::{OffscreenRenderer, RenderError};
use crate::solve::camera3d::{Camera3d, solve_camera3d};

struct PendingView {
    delta: SceneDelta,
    receipt: Scene3dReceipt,
    compute: HashSet<u64>,
    transparency: Option<super::transparency::Target>,
}

struct View<'a> {
    input: Scene3dView<'a>,
    camera: Camera3d,
    stamp: CameraStamp,
    scissor: Option<[u32; 4]>,
    pending: Option<PendingView>,
}

/// Owns every view's rollback until the coordinator confirms one submit.
pub(crate) struct Scene3dBatch<'a> {
    views: Vec<View<'a>>,
}

impl<'a> Scene3dBatch<'a> {
    pub(crate) fn preflight(
        renderer: &OffscreenRenderer,
        requests: Vec<Scene3dView<'a>>,
        frame: &FigureFrame<'_>,
        actions: &[ScissorAction],
    ) -> Result<Self, RenderError> {
        let mut used = vec![false; requests.len()];
        let mut scissors = vec![None; requests.len()];
        for (item, action) in frame.items.iter().zip(actions) {
            let FigurePrimitive::Scene3d(index) = item.primitive else {
                continue;
            };
            let index = index as usize;
            let view = requests
                .get(index)
                .ok_or_else(|| error("unknown scene view index"))?;
            if std::mem::replace(&mut used[index], true) {
                return Err(error("scene view must occur exactly once"));
            }
            let [x, y, width, height] = view.frame.clip;
            if x.checked_add(width).is_none_or(|v| v > renderer.width)
                || y.checked_add(height).is_none_or(|v| v > renderer.height)
            {
                return Err(error("invalid scene scissor"));
            }
            if let ScissorAction::Set(rect) = action {
                let left = x.max(rect.x());
                let top = y.max(rect.y());
                let right = (x + width).min(rect.x() + rect.width());
                let bottom = (y + height).min(rect.y() + rect.height());
                if right > left && bottom > top {
                    scissors[index] = Some([left, top, right - left, bottom - top]);
                }
            }
        }
        if used.iter().any(|v| !v) {
            return Err(error("unreferenced scene view"));
        }
        let mut views = Vec::with_capacity(requests.len());
        for (input, scissor) in requests.into_iter().zip(scissors) {
            if !std::sync::Arc::ptr_eq(&input.scene.runtime_id, &renderer.runtime_id) {
                return Err(error("foreign scene device"));
            }
            if !input.frame.labels.is_empty() {
                return Err(error("scene labels require outer Figure label authority"));
            }
            let camera = solve_camera3d(input.frame.camera)
                .and_then(|camera| camera.with_projected_bounds(input.frame.bounds))
                .map_err(|e| error(format!("camera: {e:?}")))?;
            let stamp = CameraStamp {
                request: input.frame.camera,
                bounds: input.frame.bounds,
                size: [renderer.width, renderer.height],
            };
            views.push(View {
                input,
                camera,
                stamp,
                scissor,
                pending: None,
            });
        }
        Ok(Self { views })
    }

    pub(crate) fn has_views(&self) -> bool {
        !self.views.is_empty()
    }
    pub(crate) fn has_visible_views(&self) -> bool {
        self.views.iter().any(|v| v.scissor.is_some())
    }

    pub(crate) fn prepare(
        &mut self,
        renderer: &OffscreenRenderer,
        uploads: &mut FrameUploads,
        token: FrameToken,
    ) -> Result<(), RenderError> {
        for view in &mut self.views {
            let scene = &mut view.input.scene;
            let delta = scene.stage(
                renderer,
                std::mem::take(&mut view.input.frame.changes),
                view.input.frame.active,
            )?;
            let dirty: HashSet<_> = delta.replaced.iter().copied().collect();
            view.pending = Some(PendingView {
                receipt: Scene3dReceipt {
                    geometry_upload_bytes: delta.bytes,
                    object_count: scene.objects.len(),
                    ..Default::default()
                },
                delta,
                compute: HashSet::new(),
                transparency: None,
            });
            let pending = view
                .pending
                .as_mut()
                .ok_or_else(|| error("missing staged scene"))?;
            if view.scissor.is_none() {
                continue;
            }
            if scene
                .objects
                .values()
                .any(|o| matches!(o, Object::Translucent(..)))
            {
                pending.transparency = Some(super::transparency::Transparency::target(renderer)?);
            }
            let camera_changed = scene.camera_stamp != Some(view.stamp);
            for (&id, object) in &mut scene.objects {
                if !camera_changed && !dirty.contains(&id) {
                    continue;
                }
                match object {
                    Object::Line { source, .. } => {
                        source
                            .stage_camera(uploads, token, &view.camera, 1e-5)
                            .map_err(error)?;
                        pending.compute.insert(id);
                    }
                    Object::Mesh(mesh) | Object::Translucent(mesh, _) => mesh
                        .stage_camera(uploads, token, &view.camera, view.input.frame.camera)
                        .map_err(error)?,
                    Object::Scatter(scatter) => {
                        if scatter
                            .stage_frame(uploads, token, &view.camera, view.stamp.size)
                            .map_err(error)?
                        {
                            pending.receipt.index_upload_bytes += u64::from(scatter.len()) * 4;
                        }
                    }
                }
                pending.receipt.camera_upload_bytes += 80;
            }
        }
        Ok(())
    }

    pub(crate) fn encode_compute(&self, encoder: &mut wgpu::CommandEncoder) {
        for view in &self.views {
            let Some(pending) = view.pending.as_ref() else {
                continue;
            };
            for id in &pending.compute {
                if let Object::Line { source, draw, .. } = &view.input.scene.objects[id] {
                    source.encode(&view.input.scene.projection, encoder);
                    draw.encode_compaction(encoder);
                }
            }
        }
    }

    /// Only the scratch accumulation pass clears its own color. The coordinator alone clears, resolves and submits.
    pub(crate) fn encode_view(
        &self,
        index: u32,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        depth: &wgpu::TextureView,
    ) -> u64 {
        let view = &self.views[index as usize]; // preflight proved the index
        let Some([x, y, width, height]) = view.scissor else {
            return 0;
        };
        let scene = &view.input.scene;
        let transparent = view.pending.as_ref().and_then(|p| p.transparency.as_ref());
        let color_attachment = || {
            Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ composition scene depth epoch"),
                color_attachments: &[color_attachment()],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: if transparent.is_some() {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_scissor_rect(x, y, width, height);
            for id in view.input.frame.active {
                if let Object::Mesh(mesh) = &scene.objects[id] {
                    mesh.draw(&scene.mesh, &mut pass);
                }
            }
        }
        if let Some(target) = transparent {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ composition mesh optical depth"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_scissor_rect(x, y, width, height);
            for id in view.input.frame.active {
                if let Object::Translucent(mesh, pipeline) = &scene.objects[id] {
                    mesh.draw(pipeline, &mut pass);
                }
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ composition scene foreground"),
                color_attachments: &[color_attachment()],
                ..Default::default()
            });
            pass.set_scissor_rect(x, y, width, height);
            if let Some(target) = transparent {
                target.composite(&mut pass);
            }
            for id in view.input.frame.active {
                match &scene.objects[id] {
                    Object::Line { draw, .. } => draw.draw(&mut pass),
                    Object::Scatter(scatter) => scatter.draw(&scene.scatter, &mut pass),
                    Object::Mesh(_) | Object::Translucent(..) => {}
                }
            }
        }
        2 + u64::from(transparent.is_some())
    }

    pub(crate) fn receipts(&self) -> Vec<Scene3dReceipt> {
        self.views
            .iter()
            .filter_map(|v| v.pending.as_ref().map(|p| p.receipt.clone()))
            .collect()
    }

    /// Infallible publication after submit; dropping the ledger earlier rolls back.
    pub(crate) fn commit(&mut self) {
        for view in &mut self.views {
            if view.pending.take().is_some() {
                view.input.scene.camera_stamp = view.scissor.map(|_| view.stamp);
            }
        }
    }
}

impl Drop for Scene3dBatch<'_> {
    fn drop(&mut self) {
        for view in &mut self.views {
            let Some(pending) = view.pending.take() else {
                continue;
            };
            let scene = &mut view.input.scene;
            scene.size = pending.delta.previous_size;
            for id in pending.delta.replaced {
                scene.objects.remove(&id);
            }
            scene.objects.extend(pending.delta.previous);
            scene.camera_stamp = None;
            for object in scene.objects.values_mut() {
                if let Object::Scatter(scatter) = object {
                    scatter.abort_frame();
                }
            }
        }
    }
}
