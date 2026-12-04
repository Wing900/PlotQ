//! Native window scene; geometry stays resident across orbit and resize.
use super::{Acquired, PresentOutcome, SurfaceRenderer};
use crate::{
    render::{
        Mesh3dVertex, RenderError,
        backends::offscreen::axes3d::axis_geometry,
        primitives::{
            mesh3d::{DEPTH_FORMAT, ResidentMesh},
            stroke::{
                LineAppearance, LineTargetInfo,
                projected3d::{MAX_EDGES, ProjectedStroke3d, Stroke3dPipeline, Stroke3dStyle},
            },
        },
        projection3d::{ProjectionPipeline, ResidentSegments},
    },
    solve::camera3d::{Camera3dRequest, solve_camera3d},
};

struct Stroke {
    source: ResidentSegments,
    draw: ProjectedStroke3d,
    style: Stroke3dStyle,
    retired_draw: crate::render::Transfer3dStats,
}
#[derive(Default)]
pub(super) struct Native3d {
    mesh: Option<ResidentMesh>,
    mesh_pipeline: Option<wgpu::RenderPipeline>,
    strokes: Option<(ProjectionPipeline, Stroke3dPipeline)>,
    line: Option<Stroke>,
    line_history: crate::render::Transfer3dStats,
    axes: Option<Stroke>,
    grid: Option<Stroke>,
    #[cfg(feature = "gpu-text")]
    ticks: Vec<([f64; 3], String)>,
    anchors: Option<crate::render::backends::offscreen::axes3d::AxisAnchors>,
    #[cfg(feature = "gpu-text")]
    text: Option<crate::render::primitives::text::TextResources>,
    target_size: Option<(u32, u32)>,
    depth: Option<wgpu::TextureView>,
}

impl SurfaceRenderer<'_> {
    /// Install one opaque indexed mesh for native window drawing.
    pub fn set_mesh3d(
        &mut self,
        vertices: &[Mesh3dVertex],
        indices: &[u32],
    ) -> Result<(), RenderError> {
        if self.native3d.mesh_pipeline.is_none() {
            self.native3d.mesh_pipeline = Some(
                ResidentMesh::pipeline(&self.device, self.samples, self.config.format)
                    .map_err(RenderError::Mesh3d)?,
            );
        }
        self.native3d.mesh = Some(
            ResidentMesh::new(
                &self.device,
                self.native3d.mesh_pipeline.as_ref().unwrap(),
                vertices,
                indices,
            )
            .map_err(RenderError::Mesh3d)?,
        );
        Ok(())
    }

    fn target3d(&self) -> LineTargetInfo {
        LineTargetInfo {
            width: self.config.width,
            height: self.config.height,
            sample_count: self.samples,
        }
    }

    fn build_stroke3d(
        &mut self,
        points: &[[f64; 3]],
        style: Stroke3dStyle,
    ) -> Result<Stroke, RenderError> {
        if !(2..=MAX_EDGES as usize + 1).contains(&points.len()) {
            return Err(RenderError::Line3d(
                "invalid native window stroke length".into(),
            ));
        }
        if self.native3d.strokes.is_none() {
            self.native3d.strokes = Some((
                ProjectionPipeline::new(&self.device)
                    .map_err(|e| RenderError::Line3d(format!("projection pipeline: {e:?}")))?,
                Stroke3dPipeline::new(&self.device, self.config.format, self.samples)?,
            ));
        }
        let (projection, pipeline) = self.native3d.strokes.as_ref().unwrap();
        let source = ResidentSegments::new(&self.device, projection, points)
            .map_err(|e| RenderError::Line3d(format!("points: {e:?}")))?;
        let draw = ProjectedStroke3d::new(&self.device, pipeline, &source, self.target3d(), style)?;
        Ok(Stroke {
            source,
            draw,
            style,
            retired_draw: Default::default(),
        })
    }

    /// Install the foreground data line for native window drawing.
    pub fn set_line3d(
        &mut self,
        points: &[[f64; 3]],
        style: Stroke3dStyle,
    ) -> Result<(), RenderError> {
        let replacement = self.build_stroke3d(points, style)?;
        if let Some(old) = self.native3d.line.replace(replacement) {
            self.native3d.line_history = self.native3d.line_history
                + old.source.transfer_stats()
                + old.draw.transfer_stats()
                + old.retired_draw;
        }
        Ok(())
    }

    /// Patch fixed finite data-line vertices transactionally, retaining source and draw bindings.
    /// Slots are current resident indices; topology, style and anchor cannot change.
    pub fn update_line3d_points(
        &mut self,
        patches: &[(usize, [f64; 3])],
    ) -> Result<(), RenderError> {
        self.native3d
            .line
            .as_mut()
            .ok_or_else(|| RenderError::Line3d("no resident line".into()))?
            .source
            .update_points(&self.queue, patches)
            .map_err(|e| RenderError::Line3d(format!("point patch: {e:?}")))
    }

    /// Lifetime data-line payloads/resources, including replaced and resize adapters.
    /// Excludes axes/grid/mesh/text and target/driver resources.
    pub fn line3d_transfer_stats(&self) -> crate::render::Transfer3dStats {
        self.native3d.line_history
            + self.native3d.line.as_ref().map_or(Default::default(), |s| {
                s.source.transfer_stats() + s.draw.transfer_stats() + s.retired_draw
            })
    }

    /// Install a fixed-corner XYZ triad with tick marks.
    pub fn set_axes3d(
        &mut self,
        limits: [[f64; 2]; 3],
        intervals: u32,
        rgb: [f32; 3],
    ) -> Result<(), RenderError> {
        let (points, anchors) = axis_geometry(limits, intervals)?;
        let axes = self.build_stroke3d(
            &points,
            Stroke3dStyle {
                width_px: 2.,
                rgb_srgb: rgb,
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        )?;
        let origin = limits.map(|v| v[0]);
        let end = limits.map(|v| v[1]);
        let mut grid = Vec::new();
        #[cfg(feature = "gpu-text")]
        let mut ticks = Vec::new();
        for axis in 0..3 {
            for i in 1..intervals {
                let u = f64::from(i) / f64::from(intervals);
                let mut at = origin;
                at[axis] = origin[axis] + (end[axis] - origin[axis]) * u;
                #[cfg(feature = "gpu-text")]
                {
                    let mut tip = at;
                    let cross = (axis + 1) % 3;
                    tip[cross] -= 0.035 * (end[cross] - origin[cross]);
                    let v = at[axis];
                    let text = if v == 0. {
                        "0".into()
                    } else if v.abs() < 0.001 || v.abs() >= 10000. {
                        format!("{v:.3e}")
                    } else {
                        format!("{v:.4}")
                            .trim_end_matches('0')
                            .trim_end_matches('.')
                            .to_owned()
                    };
                    ticks.push((tip, text));
                }
                if axis < 2 {
                    let mut to = at;
                    to[1 - axis] = end[1 - axis];
                    grid.extend([at, to, [f64::NAN; 3]]);
                }
            }
        }
        let grid = if grid.pop().is_some() {
            Some(self.build_stroke3d(
                &grid,
                Stroke3dStyle {
                    width_px: 1.,
                    rgb_srgb: [0.23, 0.29, 0.38],
                    appearance: LineAppearance::default(),
                    projected_bounds: [[-0.125, 0.125]; 2],
                },
            )?)
        } else {
            None
        };
        self.native3d.axes = Some(axes);
        self.native3d.grid = grid;
        #[cfg(feature = "gpu-text")]
        {
            self.native3d.ticks = ticks;
        }
        self.native3d.anchors = Some(anchors);
        Ok(())
    }

    fn update_targets3d(&mut self) -> Result<(), RenderError> {
        let size = (self.config.width, self.config.height);
        if self.native3d.target_size != Some(size) {
            let target = self.target3d();
            for stroke in self
                .native3d
                .axes
                .iter_mut()
                .chain(self.native3d.line.iter_mut())
                .chain(self.native3d.grid.iter_mut())
            {
                let replacement = ProjectedStroke3d::new(
                    &self.device,
                    &self.native3d.strokes.as_ref().unwrap().1,
                    &stroke.source,
                    target,
                    stroke.style,
                )?;
                stroke.retired_draw = stroke.retired_draw + stroke.draw.transfer_stats();
                stroke.draw = replacement;
            }
            self.native3d.depth = None;
            self.native3d.target_size = Some(size);
        }
        if self.native3d.mesh.is_some() && self.native3d.depth.is_none() {
            self.native3d.depth = Some(
                self.device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("PlotQ window native depth"),
                        size: wgpu::Extent3d {
                            width: size.0,
                            height: size.1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: self.samples,
                        dimension: wgpu::TextureDimension::D2,
                        format: DEPTH_FORMAT,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default()),
            );
        }
        Ok(())
    }
    /// Draw the resident native scene directly to the window.
    pub fn draw_scene3d(
        &mut self,
        request: Camera3dRequest,
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_native3d(
            request,
            #[cfg(feature = "gpu-text")]
            None,
        )
    }

    /// Present a native scene with shaped X, Y and Z titles in the same submission.
    #[cfg(feature = "gpu-text")]
    pub fn draw_scene3d_with_labels(
        &mut self,
        request: Camera3dRequest,
        service: &mut crate::text::TextService,
        titles: &[std::sync::Arc<crate::text::ShapedText>; 3],
        color: [u8; 4],
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_native3d(request, Some((service, titles, color)))
    }

    fn draw_native3d(
        &mut self,
        request: Camera3dRequest,
        #[cfg(feature = "gpu-text")] labels: Option<(
            &mut crate::text::TextService,
            &[std::sync::Arc<crate::text::ShapedText>; 3],
            [u8; 4],
        )>,
    ) -> Result<PresentOutcome, RenderError> {
        self.last_line_stats = None;
        self.last_frame_stats = None;
        if self.suspended {
            return Ok(PresentOutcome::Skipped);
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        self.update_targets3d()?;
        let camera =
            solve_camera3d(request).map_err(|e| RenderError::Mesh3d(format!("camera: {e:?}")))?;
        let frame = match self.acquire() {
            Acquired::Frame(frame) => frame,
            Acquired::Skipped => {
                self.skipped_frames += 1;
                return Ok(PresentOutcome::Skipped);
            }
            Acquired::Failed(e) => return Err(e),
        };
        let view = frame.texture.create_view(&Default::default());
        let mesh = self.native3d.mesh.as_ref();
        let strokes = || self.native3d.axes.iter().chain(&self.native3d.line);
        let scatter = self.scatter3d.active.as_mut();
        let overlays = strokes().next().is_some() || scatter.is_some();
        if mesh.is_none() && !overlays {
            return Err(RenderError::Mesh3d("empty native window scene".into()));
        }
        if let Some(mesh) = mesh {
            mesh.prepare(&self.queue, &camera, request)
                .map_err(RenderError::Mesh3d)?;
        }
        if let Some(scatter) = scatter {
            scatter
                .prepare(
                    &self.queue,
                    &camera,
                    self.config.width,
                    self.config.height,
                    None,
                )
                .map_err(RenderError::Scatter3d)?;
        }
        let scatter = self.scatter3d.active.as_ref();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let grid = self.native3d.grid.as_ref();
        for stroke in grid.into_iter().chain(strokes()) {
            stroke
                .source
                .write_camera(&self.queue, &camera, 1e-5)
                .map_err(|e| RenderError::Line3d(format!("camera uniform: {e:?}")))?;
            stroke
                .source
                .encode(&self.native3d.strokes.as_ref().unwrap().0, &mut encoder);
            stroke.draw.encode_compaction(&mut encoder);
        }
        let target = self.multisampled.as_ref().unwrap_or(&view);
        let resolve = self.multisampled.as_ref().map(|_| &view);
        if let Some(grid) = grid {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ 3D floor grid"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            grid.draw.draw(&mut pass);
        }
        if let Some(mesh) = mesh {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ 3D opaque mesh"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: if overlays { None } else { resolve },
                    ops: wgpu::Operations {
                        load: if grid.is_some() {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(self.background)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: self.native3d.depth.as_ref().unwrap(),
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            mesh.draw(self.native3d.mesh_pipeline.as_ref().unwrap(), &mut pass);
        }
        if overlays {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ 3D overlays"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: if mesh.is_some() || grid.is_some() {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(self.background)
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            for stroke in strokes() {
                stroke.draw.draw(&mut pass);
            }
            if let Some(scatter) = scatter.as_ref() {
                scatter.draw(self.scatter3d.pipeline.as_ref().unwrap(), &mut pass);
            }
        }
        #[cfg(feature = "gpu-text")]
        if let (Some((service, titles, color)), Some(anchors)) = (labels, self.native3d.anchors) {
            use crate::render::primitives::text::{TextAreaSpec, TextOverlay, TextResources};
            use crate::solve::camera3d::divide_clip;
            let (width, height) = (self.config.width, self.config.height);
            let mut specs: Vec<_> = anchors
                .into_iter()
                .zip(titles)
                .filter_map(|((_, xyz), title)| {
                    let [x, y, _] = divide_clip(camera.project_homogeneous(xyz)?, 1e-5)?;
                    if !(-0.125..0.125).contains(&x) || !(-0.125..0.125).contains(&y) {
                        return None;
                    }
                    Some(TextAreaSpec::from_top_left(
                        title.clone(),
                        (0.5 + 4. * x) * f64::from(width) + 4.,
                        (0.5 + 4. * y) * f64::from(height),
                        height,
                        color,
                    ))
                })
                .collect();
            use crate::text::{TextStyle, TextWrap};
            let mut occupied: Vec<[f64; 2]> = anchors
                .into_iter()
                .filter_map(|(_, xyz)| {
                    let [x, y, _] = divide_clip(camera.project_homogeneous(xyz)?, 1e-5)?;
                    Some([
                        (0.5 + 4. * x) * f64::from(width),
                        (0.5 + 4. * y) * f64::from(height),
                    ])
                })
                .collect();
            for (xyz, value) in &self.native3d.ticks {
                let Some([x, y, _]) = camera
                    .project_homogeneous(*xyz)
                    .and_then(|p| divide_clip(p, 1e-5))
                else {
                    continue;
                };
                let px = (0.5 + 4. * x) * f64::from(width);
                let py = (0.5 + 4. * y) * f64::from(height);
                if px < 4.
                    || px > f64::from(width) - 60.
                    || py < 14.
                    || py > f64::from(height)
                    || occupied
                        .iter()
                        .any(|p| (px - p[0]).abs() < 58. && (py - p[1]).abs() < 15.)
                {
                    continue;
                }
                let (shaped, _) = service
                    .measure_handle(
                        value,
                        TextStyle {
                            font_size_pt: 9.,
                            dpi: 96.,
                            weight: 400,
                            italic: false,
                            wrap: TextWrap::None,
                        },
                    )
                    .map_err(|e| RenderError::DeviceRequest(e.to_string()))?;
                specs.push(TextAreaSpec::from_top_left(
                    shaped,
                    px + 3.,
                    py,
                    height,
                    color,
                ));
                occupied.push([px, py]);
            }
            if !specs.is_empty() {
                let err = |e: crate::render::primitives::text::TextRenderError| {
                    RenderError::DeviceRequest(e.to_string())
                };
                if self.native3d.text.is_none() {
                    self.native3d.text = Some(
                        TextResources::new(
                            &self.device,
                            &self.queue,
                            self.config.format,
                            width,
                            height,
                        )
                        .map_err(err)?,
                    );
                }
                let resources = self.native3d.text.as_mut().unwrap();
                if (resources.width(), resources.height()) != (width, height) {
                    resources.resize(&self.queue, width, height);
                }
                let mut text =
                    TextOverlay::prepare(resources, service, &specs, &self.device, &self.queue)
                        .map_err(err)?;
                text.encode_into(resources, &mut encoder, &view)
                    .map_err(err)?;
            }
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(PresentOutcome::Submitted)
    }
}
