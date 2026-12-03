//! Adapt owned Figure primitives to the existing transactional GPU resources.
use super::*;
use crate::{
    model::figure::scene_geometry::{SceneLineCap, SceneLineJoin, ScenePrimitive},
    render::primitives::stroke::{LineAppearance, LineCap, LineJoin},
};

impl Scene3d {
    pub(super) fn scatter(
        &self,
        renderer: &OffscreenRenderer,
        points: &[Scatter3dPoint],
        diameter: f32,
    ) -> Result<(Object, u64), RenderError> {
        let object = ResidentScatter::new(&renderer.device, &self.scatter, points, diameter, true)
            .map_err(error)?;
        Ok((Object::Scatter(Box::new(object)), points.len() as u64 * 32))
    }

    pub(super) fn mesh(
        &self,
        renderer: &OffscreenRenderer,
        vertices: &[Mesh3dVertex],
        indices: &[u32],
    ) -> Result<(Object, u64), RenderError> {
        let object =
            ResidentMesh::new(&renderer.device, &self.mesh, vertices, indices).map_err(error)?;
        Ok((
            Object::Mesh(object),
            vertices.len() as u64 * 24 + indices.len() as u64 * 4,
        ))
    }

    pub(super) fn input(
        &self,
        renderer: &OffscreenRenderer,
        id: u64,
        input: &ScenePrimitive,
    ) -> Result<(Object, u64), RenderError> {
        match input {
            ScenePrimitive::Line { xyz, style } => {
                let retained = self.objects.get(&id).and_then(|r| r.input.as_deref())
                    .is_some_and(|old| matches!(old, ScenePrimitive::Line { xyz: old, .. } if Arc::ptr_eq(old, xyz)));
                self.line(
                    renderer,
                    id,
                    if retained { None } else { Some(xyz) },
                    Stroke3dStyle {
                        width_px: style.width,
                        rgb_srgb: [style.color[0], style.color[1], style.color[2]],
                        appearance: LineAppearance {
                            cap: match style.cap {
                                SceneLineCap::Butt => LineCap::Butt,
                                SceneLineCap::Round => LineCap::Round,
                                SceneLineCap::Square => LineCap::Square,
                            },
                            join: match style.join {
                                SceneLineJoin::Miter => LineJoin::Miter,
                                SceneLineJoin::Round => LineJoin::Round,
                                SceneLineJoin::Bevel => LineJoin::Bevel,
                            },
                            ..Default::default()
                        },
                        projected_bounds: [[-0.125, 0.125]; 2],
                    },
                    None,
                )
            }
            ScenePrimitive::Scatter {
                xyz,
                color,
                diameter,
            } => {
                let points: Vec<_> = xyz
                    .iter()
                    .map(|&xyz| Scatter3dPoint { xyz, rgba: *color })
                    .collect();
                self.scatter(renderer, &points, *diameter)
            }
            ScenePrimitive::Mesh {
                xyz,
                indices,
                color,
            } => {
                let vertices: Vec<_> = xyz
                    .iter()
                    .map(|&xyz| Mesh3dVertex {
                        xyz,
                        rgb: [color[0], color[1], color[2]],
                    })
                    .collect();
                self.mesh(renderer, &vertices, indices)
            }
        }
    }
}
