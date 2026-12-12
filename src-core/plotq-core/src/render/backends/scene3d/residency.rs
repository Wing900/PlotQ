//! Atomic object replacement and resize adapters.
use super::*;

impl Scene3d {
    /// Create shared pipelines on the existing Figure device.
    pub fn new(renderer: &OffscreenRenderer) -> Result<Self, RenderError> {
        let pipelines = ScenePipelines::get(renderer)?;
        Ok(Self {
            runtime_id: renderer.runtime_id.clone(),
            projection: pipelines.projection.clone(),
            stroke: pipelines.stroke.clone(),
            scatter: pipelines.scatter.clone(),
            mesh: pipelines.mesh.clone(),
            objects: HashMap::new(),
            size: [renderer.width, renderer.height],
            camera_stamp: None,
        })
    }

    pub(super) fn stage(
        &mut self,
        renderer: &OffscreenRenderer,
        changes: Vec<Scene3dChange>,
        active: &[u64],
    ) -> Result<SceneDelta, RenderError> {
        if !std::sync::Arc::ptr_eq(&self.runtime_id, &renderer.runtime_id) {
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
                    alpha,
                    vertices,
                    indices,
                } => {
                    let object = if alpha == 255 {
                        Object::Mesh(
                            ResidentMesh::new(&renderer.device, &self.mesh, &vertices, &indices)
                                .map_err(error)?,
                        )
                    } else {
                        let pipeline = &transparency::Transparency::get(renderer)?.accumulation;
                        let mesh = ResidentMesh::with_alpha(
                            &renderer.device,
                            pipeline,
                            &vertices,
                            &indices,
                            alpha,
                        )
                        .map_err(error)?;
                        Object::Translucent(mesh, pipeline.clone())
                    };
                    bytes += vertices.len() as u64 * 24 + indices.len() as u64 * 4;
                    (id, object)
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
                        Object::Line {
                            source: source.clone(),
                            style: *style,
                            draw: ProjectedStroke3d::new(
                                &renderer.device,
                                &self.stroke,
                                source,
                                target,
                                *style,
                            )?,
                        },
                    ));
                }
            }
        }
        // Keep previous adapters as well as replaced geometry in the ledger.
        // A failed multi-view frame must restore both kinds of resource.
        pending.extend(adapters);
        // Stage only after all replacements and resize adapters validate.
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
        if resized {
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
