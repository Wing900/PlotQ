//! Adapter to existing retained Scene3d transactions; no GPU resource pool.
use crate::{
    FrameCtx, InitCtx,
    scene::{Kind, Node},
    types::*,
};
use matplotlib_gx_core::{
    render::{
        Mesh3dVertex, OffscreenRenderer, Scatter3dPoint,
        backends::scene3d::{Scene3d, Scene3dChange, Scene3dFrame, Scene3dView},
        primitives::stroke::projected3d::{MAX_EDGES, Stroke3dStyle},
    },
    solve::camera3d::solve_camera3d,
};
use std::collections::{BTreeMap, HashSet};

pub(crate) enum Style3d {
    Line(LineStyle),
    Scatter(ScatterStyle),
    Mesh(FillStyle),
}
pub(crate) struct Object3d {
    points: Vec<[f64; 3]>,
    indices: Vec<u32>,
    style: Style3d,
    data_dirty: bool,
    style_dirty: bool,
}
impl Object3d {
    fn empty(&self) -> bool {
        self.points.len()
            < if matches!(self.style, Style3d::Line(_)) {
                2
            } else {
                1
            }
            || matches!(self.style, Style3d::Line(s) if s.width == 0.)
    }
    pub fn set_color(&mut self, color: Color) -> Result<(), AppError> {
        if !matches!(self.style, Style3d::Scatter(_)) {
            opaque(color)?;
        }
        let target = match &mut self.style {
            Style3d::Line(s) => &mut s.color,
            Style3d::Scatter(s) => &mut s.color,
            Style3d::Mesh(s) => &mut s.color,
        };
        if *target != color {
            *target = color;
            self.style_dirty = true;
        }
        Ok(())
    }
    fn change(&self, id: u64, fresh: bool, scale: f64) -> Result<Scene3dChange, AppError> {
        let size = match self.style {
            Style3d::Line(s) => s.width,
            Style3d::Scatter(s) => s.size,
            Style3d::Mesh(_) => 0.,
        } * scale;
        if !size.is_finite() || size > f64::from(f32::MAX) {
            return Err(AppError::input(
                "3D physical size exceeds native float range",
            ));
        }
        Ok(match self.style {
            Style3d::Line(style) => Scene3dChange::Line {
                id,
                points: (fresh || self.data_dirty).then(|| self.points.clone()),
                style: Stroke3dStyle {
                    width_px: (style.width * scale) as f32,
                    rgb_srgb: std::array::from_fn(|i| f32::from(style.color.0[i]) / 255.),
                    appearance: style.appearance,
                    projected_bounds: [[-0.125, 0.125]; 2],
                },
            },
            Style3d::Scatter(style) => Scene3dChange::Scatter {
                id,
                diameter: (style.size * scale) as f32,
                points: self
                    .points
                    .iter()
                    .map(|&xyz| Scatter3dPoint {
                        xyz,
                        rgba: style.color.0.map(|v| f32::from(v) / 255.),
                    })
                    .collect(),
            },
            Style3d::Mesh(style) => Scene3dChange::Mesh {
                id,
                indices: self.indices.clone(),
                vertices: self
                    .points
                    .iter()
                    .map(|&xyz| Mesh3dVertex {
                        xyz,
                        rgb: std::array::from_fn(|i| f32::from(style.color.0[i]) / 255.),
                    })
                    .collect(),
            },
        })
    }
}

struct Run {
    scene: Scene3d,
    members: HashSet<u64>,
    scale: f64,
}
#[derive(Default)]
pub(crate) struct Native3d {
    runs: Vec<Run>,
    camera: Option<Camera3dRequest>,
}
pub(crate) struct Group {
    pub first: usize,
    active: Vec<u64>,
    clip: Option<ClipRect>,
    changes: Vec<Scene3dChange>,
}
impl Native3d {
    fn set_camera(&mut self, camera: Camera3dRequest) -> Result<(), AppError> {
        solve_camera3d(camera).map_err(|e| AppError::input(format!("camera: {e:?}")))?;
        self.camera = Some(camera);
        Ok(())
    }
    pub fn prepare(
        &mut self,
        renderer: &OffscreenRenderer,
        nodes: &BTreeMap<usize, Node>,
        order: &[usize],
        scale: f64,
    ) -> Result<Vec<Group>, AppError> {
        let mut groups: Vec<Group> = Vec::new();
        let mut adjacent = false;
        for &index in order {
            let node = &nodes[&index];
            if !node.visible {
                continue;
            }
            let Kind::Three(object) = &node.kind else {
                adjacent = false;
                continue;
            };
            if object.empty() {
                continue;
            }
            if !adjacent || groups.last().is_none_or(|g| g.clip != node.clip) {
                groups.push(Group {
                    first: index,
                    active: Vec::new(),
                    clip: node.clip,
                    changes: Vec::new(),
                });
            }
            let group = groups
                .last_mut()
                .ok_or_else(|| AppError::input("missing 3D group"))?;
            group.active.push(index as u64);
            adjacent = true;
        }
        if !groups.is_empty() && self.camera.is_none() {
            return Err(AppError::input(
                "3D drawing requires set_camera3d during setup",
            ));
        }
        self.runs.truncate(groups.len());
        for (i, group) in groups.iter_mut().enumerate() {
            if i == self.runs.len() {
                self.runs.push(Run {
                    scene: Scene3d::new(renderer).map_err(AppError::backend)?,
                    members: HashSet::new(),
                    scale: 0.,
                });
            }
            let run = &self.runs[i];
            for &id in &group.active {
                let Kind::Three(object) = &nodes[&(id as usize)].kind else {
                    continue;
                };
                let fresh = !run.members.contains(&id);
                let dpi_changed = run.scale != scale && !matches!(object.style, Style3d::Mesh(_));
                if fresh || object.data_dirty || object.style_dirty || dpi_changed {
                    group.changes.push(object.change(id, fresh, scale)?);
                }
            }
        }
        Ok(groups)
    }
    pub fn views<'a>(
        &'a mut self,
        groups: &'a mut [Group],
        size: [u32; 2],
    ) -> Vec<Scene3dView<'a>> {
        let Some(camera) = self.camera else {
            return Vec::new();
        };
        let ratio = f64::from(size[0]) / f64::from(size[1]);
        self.runs
            .iter_mut()
            .zip(groups)
            .map(|(run, group)| Scene3dView {
                scene: &mut run.scene,
                frame: Scene3dFrame {
                    camera,
                    bounds: [[-0.125 * ratio, 0.125 * ratio], [-0.125, 0.125]],
                    clip: [0, 0, size[0], size[1]],
                    active: &group.active,
                    changes: std::mem::take(&mut group.changes),
                    labels: &[],
                },
            })
            .collect()
    }
    pub fn commit(&mut self, groups: &[Group], nodes: &mut BTreeMap<usize, Node>, scale: f64) {
        for (run, group) in self.runs.iter_mut().zip(groups) {
            run.members = group.active.iter().copied().collect();
            run.scale = scale;
            for id in &group.active {
                if let Some(Node {
                    kind: Kind::Three(object),
                    ..
                }) = nodes.get_mut(&(*id as usize))
                {
                    object.data_dirty = false;
                    object.style_dirty = false;
                }
            }
        }
    }
}

fn opaque(color: Color) -> Result<(), AppError> {
    if color.0[3] == 255 {
        Ok(())
    } else {
        Err(AppError::unsupported(
            "3D lines and meshes require opaque colors",
        ))
    }
}
fn vertices(points: &[[f64; 3]]) -> Result<(), AppError> {
    if points.iter().flatten().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(AppError::input("3D coordinates must be finite"))
    }
}
fn mesh(points: &[[f64; 3]], indices: &[u32]) -> Result<(), AppError> {
    vertices(points)?;
    if !indices.len().is_multiple_of(3)
        || indices.iter().any(|&i| i as usize >= points.len())
        || points.is_empty() != indices.is_empty()
    {
        return Err(AppError::input(
            "mesh requires triangle indices or entirely empty data",
        ));
    }
    Ok(())
}
fn line_style(style: LineStyle) -> Result<(), AppError> {
    crate::context::nonnegative(style.width)?;
    style.appearance.validate().map_err(AppError::input)?;
    if style.dash.is_some() {
        return Err(AppError::unsupported("3D lines require solid strokes"));
    }
    opaque(style.color)
}
fn line_points(points: &[[f64; 3]]) -> Result<(), AppError> {
    vertices(points)?;
    if points.len() > MAX_EDGES as usize + 1 {
        return Err(AppError::input("3D line exceeds engine edge limit"));
    }
    Ok(())
}
fn scatter_style(style: ScatterStyle) -> Result<(), AppError> {
    if style.size.is_finite() && style.size > 0. && style.size <= f64::from(f32::MAX) {
        Ok(())
    } else {
        Err(AppError::input(
            "3D scatter diameter must be positive and representable",
        ))
    }
}
impl InitCtx<'_> {
    /// Set an explicit shared 3D camera. Limits and projection use the existing engine.
    pub fn set_camera3d(&mut self, camera: Camera3dRequest) -> Result<(), AppError> {
        self.scene.native.set_camera(camera)
    }
    fn add_three(
        &mut self,
        points: &[[f64; 3]],
        indices: &[u32],
        style: Style3d,
    ) -> Result<Identity, AppError> {
        self.scene.push(Kind::Three(Box::new(Object3d {
            points: points.to_vec(),
            indices: indices.to_vec(),
            style,
            data_dirty: true,
            style_dirty: true,
        })))
    }
    /// Create a finite opaque solid 3D line. Empty/singleton lines have no draw.
    pub fn add_line3d(
        &mut self,
        points: impl AsRef<[[f64; 3]]>,
        style: LineStyle,
    ) -> Result<Line3dId, AppError> {
        line_points(points.as_ref())?;
        line_style(style)?;
        self.add_three(points.as_ref(), &[], Style3d::Line(style))
            .map(Line3dId)
    }
    /// Create 3D circles with a fixed logical-pixel diameter.
    pub fn add_scatter3d(
        &mut self,
        points: impl AsRef<[[f64; 3]]>,
        style: ScatterStyle,
    ) -> Result<Scatter3dId, AppError> {
        vertices(points.as_ref())?;
        scatter_style(style)?;
        self.add_three(points.as_ref(), &[], Style3d::Scatter(style))
            .map(Scatter3dId)
    }
    /// Create an opaque triangle mesh with a uniform fill color.
    pub fn add_mesh3d(
        &mut self,
        points: impl AsRef<[[f64; 3]]>,
        indices: &[u32],
        style: FillStyle,
    ) -> Result<Mesh3dId, AppError> {
        mesh(points.as_ref(), indices)?;
        opaque(style.color)?;
        self.add_three(points.as_ref(), indices, Style3d::Mesh(style))
            .map(Mesh3dId)
    }
}
impl FrameCtx<'_> {
    /// Change the shared camera without replacing source geometry.
    pub fn set_camera3d(&mut self, camera: Camera3dRequest) -> Result<(), AppError> {
        self.scene.native.set_camera(camera)
    }
    fn three(&mut self, id: Identity) -> Result<&mut Object3d, AppError> {
        match &mut self.scene.node_mut(id)?.kind {
            Kind::Three(object) => Ok(object),
            _ => Err(AppError::handle("handle is not a 3D object")),
        }
    }
    /// Replace finite line coordinates; preserve the handle and current style.
    pub fn set_line3d(&mut self, id: Line3dId, points: &[[f64; 3]]) -> Result<(), AppError> {
        line_points(points)?;
        let object = self.three(id.0)?;
        object.points = points.to_vec();
        object.data_dirty = true;
        Ok(())
    }
    /// Replace circle coordinates; preserve the handle and current style.
    pub fn set_scatter3d(&mut self, id: Scatter3dId, points: &[[f64; 3]]) -> Result<(), AppError> {
        vertices(points)?;
        let object = self.three(id.0)?;
        object.points = points.to_vec();
        object.data_dirty = true;
        Ok(())
    }
    /// Replace mesh geometry atomically after validating triangle indices.
    pub fn set_mesh3d(
        &mut self,
        id: Mesh3dId,
        points: &[[f64; 3]],
        indices: &[u32],
    ) -> Result<(), AppError> {
        mesh(points, indices)?;
        let object = self.three(id.0)?;
        object.points = points.to_vec();
        object.indices = indices.to_vec();
        object.data_dirty = true;
        Ok(())
    }
    /// Update an opaque solid 3D line style, retaining its source XYZ buffer.
    pub fn set_line3d_style(&mut self, id: Line3dId, style: LineStyle) -> Result<(), AppError> {
        line_style(style)?;
        let object = self.three(id.0)?;
        object.style = Style3d::Line(style);
        object.style_dirty = true;
        Ok(())
    }
    /// Update circle diameter/color using the native scatter replacement path.
    pub fn set_scatter3d_style(
        &mut self,
        id: Scatter3dId,
        style: ScatterStyle,
    ) -> Result<(), AppError> {
        scatter_style(style)?;
        let object = self.three(id.0)?;
        object.style = Style3d::Scatter(style);
        object.style_dirty = true;
        Ok(())
    }
    /// Update an opaque mesh fill while preserving its CPU geometry and handle.
    pub fn set_mesh3d_style(&mut self, id: Mesh3dId, style: FillStyle) -> Result<(), AppError> {
        self.set_color(id, style.color)
    }
}
