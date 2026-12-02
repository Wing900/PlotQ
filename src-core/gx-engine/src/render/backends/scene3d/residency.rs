//! Atomic object replacement and resize adapters.
use super::*;

impl Scene3d {
    /// Create shared pipelines on the existing Figure device.
    pub fn new(renderer: &OffscreenRenderer) -> Result<Self, RenderError> {
        Ok(Self {
            device: renderer.device.clone(),
            projection: ProjectionPipeline::new(&renderer.device)
                .map_err(|e| error(format!("{e:?}")))?,
            stroke: Stroke3dPipeline::new(
                &renderer.device,
                TARGET_FORMAT,
                renderer.info.sample_count,
            )?,
            scatter: ResidentScatter::pipeline(
                &renderer.device,
                renderer.info.sample_count,
                TARGET_FORMAT,
            )
            .map_err(error)?,
            mesh: ResidentMesh::pipeline(
                &renderer.device,
                renderer.info.sample_count,
                TARGET_FORMAT,
            )
            .map_err(error)?,
            objects: HashMap::new(),
            size: [renderer.width, renderer.height],
            depth: depth(renderer),
        })
    }

    pub(super) fn stage(
        &mut self,
        renderer: &OffscreenRenderer,
        changes: Vec<Scene3dChange>,
        active: &[u64],
    ) -> Result<SceneDelta, RenderError> {
        if self.device != renderer.device {
            return Err(error("foreign scene device"));
        }
        let ids: HashSet<_> = active.iter().copied().collect();
        if ids.len() != active.len() {
            return Err(error("duplicate scene identity"));
        }
        let mut pending = HashMap::new();
        let mut bytes = 0;
        let target = LineTargetInfo {
            width: renderer.width,
            height: renderer.height,
            sample_count: renderer.info.sample_count,
        };
        for change in changes {
            let (id, object) = match change {
                Scene3dChange::Line { id, points, style } => {
                    let source = if let Some(points) = points {
                        let source =
                            ResidentSegments::new(&renderer.device, &self.projection, &points)
                                .map_err(|e| error(format!("{e:?}")))?;
                        bytes += points.len() as u64 * 16;
                        Arc::new(source)
                    } else if let Some(Object::Line { source, .. }) = self.objects.get(&id) {
                        source.clone()
                    } else {
                        return Err(error("missing line geometry"));
                    };
                    let draw = ProjectedStroke3d::new(
                        &renderer.device,
                        &self.stroke,
                        &source,
                        target,
                        style,
                    )?;
                    (
                        id,
                        Object::Line {
                            source,
                            draw,
                            style,
                        },
                    )
                }
                Scene3dChange::Scatter {
                    id,
                    points,
                    diameter,
                } => {
                    let object = ResidentScatter::new(
                        &renderer.device,
                        &self.scatter,
                        &points,
                        diameter,
                        true,
                    )
                    .map_err(error)?;
                    bytes += points.len() as u64 * 32;
                    (id, Object::Scatter(Box::new(object)))
                }
                Scene3dChange::Mesh {
                    id,
                    vertices,
                    indices,
                } => {
                    let object =
                        ResidentMesh::new(&renderer.device, &self.mesh, &vertices, &indices)
                            .map_err(error)?;
                    bytes += vertices.len() as u64 * 24 + indices.len() as u64 * 4;
                    (id, Object::Mesh(object))
                }
            };
            if !ids.contains(&id) || pending.insert(id, object).is_some() {
                return Err(error("invalid scene replacement identity"));
            }
        }
        if ids
            .iter()
            .any(|id| !pending.contains_key(id) && !self.objects.contains_key(id))
        {
            return Err(error("unknown scene identity"));
        }
        // Resize adapters only: original XYZ buffers remain resident.
        let resized = self.size != [renderer.width, renderer.height];
        let previous_size = self.size;
        let mut adapters = Vec::new();
        if resized {
            for (&id, object) in &self.objects {
                if ids.contains(&id)
                    && !pending.contains_key(&id)
                    && let Object::Line { source, style, .. } = object
                {
                    adapters.push((
                        id,
                        ProjectedStroke3d::new(
                            &renderer.device,
                            &self.stroke,
                            source,
                            target,
                            *style,
                        )?,
                    ));
                }
            }
        }
        // Publish only after all replacements and resize adapters validate.
        let replaced: Vec<_> = pending.keys().copied().collect();
        let retired: Vec<_> = self
            .objects
            .keys()
            .filter(|id| !ids.contains(id) || pending.contains_key(id))
            .copied()
            .collect();
        let previous = retired
            .into_iter()
            .filter_map(|id| self.objects.remove(&id).map(|object| (id, object)))
            .collect();
        self.objects.extend(pending);
        for (id, replacement) in adapters {
            if let Some(Object::Line { draw, .. }) = self.objects.get_mut(&id) {
                *draw = replacement;
            }
        }
        if resized {
            self.depth = depth(renderer);
            self.size = [renderer.width, renderer.height];
        }
        Ok(SceneDelta {
            bytes,
            replaced,
            previous,
            previous_size,
        })
    }
}
