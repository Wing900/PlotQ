//! Atomic object replacement and resize adapters.
use super::*;

impl Scene3d {
    pub(super) fn line(
        &self,
        renderer: &OffscreenRenderer,
        id: u64,
        points: Option<&[[f64; 3]]>,
        style: Stroke3dStyle,
        axes: Option<Axes3dInput>,
    ) -> Result<(Object, u64), RenderError> {
        let (source, bytes) = if let Some(points) = points {
            let source = ResidentSegments::new(&renderer.device, &self.projection, points)
                .map_err(|e| error(format!("{e:?}")))?;
            (Arc::new(source), points.len() as u64 * 16)
        } else if let Some(ResidentObject {
            resource: Object::Line { source, .. },
            ..
        }) = self.objects.get(&id)
        {
            (source.clone(), 0)
        } else {
            return Err(error("missing line geometry"));
        };
        let draw = ProjectedStroke3d::new(
            &renderer.device,
            &self.stroke,
            &source,
            LineTargetInfo {
                width: renderer.width,
                height: renderer.height,
                sample_count: renderer.info.sample_count,
            },
            style,
        )?;
        Ok((
            Object::Line {
                source,
                draw,
                style,
                axes: axes.map(Arc::new),
            },
            bytes,
        ))
    }

    /// Create shared pipelines on the existing Figure device.
    pub fn new(renderer: &OffscreenRenderer) -> Result<Self, RenderError> {
        let pipelines = ScenePipelines::get(renderer)?;
        Ok(Self {
            device: renderer.device.clone(),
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
        if self.device != renderer.device {
            return Err(error("foreign scene device"));
        }
        let ids: HashSet<_> = active.iter().copied().collect();
        if ids.len() != active.len() {
            return Err(error("duplicate scene identity"));
        }
        let mut pending = HashMap::new();
        let mut seen = HashSet::new();
        let mut bytes = 0;
        let target = LineTargetInfo {
            width: renderer.width,
            height: renderer.height,
            sample_count: renderer.info.sample_count,
        };
        for change in changes {
            let id = match &change {
                Scene3dChange::Input { id, .. }
                | Scene3dChange::Axes { id, .. }
                | Scene3dChange::Line { id, .. }
                | Scene3dChange::Scatter { id, .. }
                | Scene3dChange::Mesh { id, .. } => *id,
            };
            if !ids.contains(&id) || !seen.insert(id) {
                return Err(error("invalid scene replacement identity"));
            }
            let source_input = match &change {
                Scene3dChange::Input { input, .. } => Some(input.clone()),
                _ => None,
            };
            let (id, object) = match change {
                Scene3dChange::Input { id, input } => {
                    if self
                        .objects
                        .get(&id)
                        .and_then(|r| r.input.as_ref())
                        .is_some_and(|old| Arc::ptr_eq(old, &input))
                    {
                        continue;
                    }
                    let (object, uploaded) = self.input(renderer, id, &input)?;
                    bytes += uploaded;
                    (id, object)
                }
                Scene3dChange::Axes { id, input } => {
                    if let Some(ResidentObject {
                        resource:
                            Object::Line {
                                axes: Some(old), ..
                            },
                        ..
                    }) = self.objects.get(&id)
                        && old.same_input(input)
                    {
                        continue;
                    }
                    let (object, uploaded) = self.line(
                        renderer,
                        id,
                        Some(&input.points()),
                        input.style(),
                        Some(input),
                    )?;
                    bytes += uploaded;
                    (id, object)
                }
                Scene3dChange::Line { id, points, style } => {
                    let (object, uploaded) =
                        self.line(renderer, id, points.as_deref(), style, None)?;
                    bytes += uploaded;
                    (id, object)
                }
                Scene3dChange::Scatter {
                    id,
                    points,
                    diameter,
                } => {
                    let (object, uploaded) = self.scatter(renderer, &points, diameter)?;
                    bytes += uploaded;
                    (id, object)
                }
                Scene3dChange::Mesh {
                    id,
                    vertices,
                    indices,
                } => {
                    let (object, uploaded) = self.mesh(renderer, &vertices, &indices)?;
                    bytes += uploaded;
                    (id, object)
                }
            };
            pending.insert(
                id,
                ResidentObject {
                    resource: object,
                    input: source_input,
                },
            );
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
            for (&id, resident) in &self.objects {
                if ids.contains(&id)
                    && !pending.contains_key(&id)
                    && let Object::Line {
                        source,
                        style,
                        axes,
                        ..
                    } = &resident.resource
                {
                    adapters.push((
                        id,
                        ResidentObject {
                            resource: Object::Line {
                                source: source.clone(),
                                style: *style,
                                axes: axes.clone(),
                                draw: ProjectedStroke3d::new(
                                    &renderer.device,
                                    &self.stroke,
                                    source,
                                    target,
                                    *style,
                                )?,
                            },
                            input: resident.input.clone(),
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
