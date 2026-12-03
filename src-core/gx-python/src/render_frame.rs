//! Shared Python frame parsing and one native composition submission.
use crate::{
    bindings::LineSession,
    rendering::{FigureRenderer, clip, required, rgba, runtime, value},
};
use matplotlib_gx_core::render::{
    LineAppearance, LineRenderRequest, LineView,
    chart::figure::{FigureFrame, FigureItem, FigurePrimitive, FigureRect},
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use std::sync::Arc;

impl FigureRenderer {
    pub(super) fn draw_frame_impl<'py>(
        &mut self,
        py: Python<'py>,
        lines: Option<&LineSession>,
        description: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        self.ensure_open()?;
        if let Some(lines) = lines
            && (!Arc::ptr_eq(&self.owner, &lines.owner) || lines.store.stats().closed)
        {
            return Err(runtime("foreign or closed line session"));
        }
        let legacy;
        let description = if description.contains("composition")? {
            description
        } else {
            legacy = description.copy()?;
            let items = required(description, "items")?.cast_into::<PyList>()?;
            let wrapped = self.composition.wrap_legacy(
                py,
                &items,
                matplotlib_gx_core::render::chart::composition::ViewKind::Cartesian2d,
                [self.width, self.height],
                self.background,
                self.dpi,
            )?;
            legacy.set_item("composition", required(&wrapped, "composition")?)?;
            &legacy
        };
        let decoded = self.composition.decode(
            description,
            [self.width, self.height],
            4,
            self.background,
            self.dpi,
        )?;
        let mut candidate = decoded.candidate;
        self.sync_text_generation(candidate.text.generation);
        let mut scene_payloads = Vec::new();
        #[cfg(feature = "render")]
        let collection_object = description.get_item("collections")?;
        #[cfg(feature = "render")]
        let collection_authority = collection_object
            .as_ref()
            .map(|s| s.extract::<PyRef<'_, crate::collections::CollectionSession>>())
            .transpose()?;
        #[cfg(feature = "render")]
        if let Some(collections) = collection_authority.as_ref() {
            collections.require_open()?;
            if !self
                .collection_owner
                .as_ref()
                .is_some_and(|owner| Arc::ptr_eq(owner, &collections.owner))
            {
                return Err(runtime("foreign or unbound collection session"));
            }
        }
        #[cfg(feature = "render")]
        let mut marker_requests = Vec::new();
        let image_object = description.get_item("images")?;
        let image_authority = image_object
            .as_ref()
            .map(|s| s.extract::<PyRef<'_, crate::images::ImageSession>>())
            .transpose()?;
        if let Some(images) = image_authority.as_ref() {
            images.require_open()?;
            if !self
                .image_owner
                .as_ref()
                .is_some_and(|owner| Arc::ptr_eq(owner, &images.owner))
            {
                return Err(runtime("foreign or unbound image session"));
            }
        }
        let fill_object = description.get_item("fills")?;
        let fill_authority = fill_object
            .as_ref()
            .map(|s| s.extract::<PyRef<'_, crate::fills::FillSession>>())
            .transpose()?;
        if let Some(fills) = fill_authority.as_ref() {
            fills.require_open()?;
            if !self
                .fill_owner
                .as_ref()
                .is_some_and(|owner| Arc::ptr_eq(owner, &fills.owner))
            {
                return Err(runtime("foreign or unbound fill session"));
            }
        }
        let mut fill_requests = Vec::new();
        let mut used_fills = std::collections::HashSet::new();
        let mut image_requests = Vec::new();
        let entries = decoded.entries;
        let mut user_specs = Vec::new();
        let mut decorations = Vec::new();
        let mut items = Vec::new();
        let mut labels = Vec::new();
        // All Python parsing and semantic validation precede GPU frame encoding.
        let mut sources = Vec::new();
        for entry in entries.iter() {
            if let crate::composition::FrameEntry::Scene { id, clip: clipping } = entry {
                let index = u32::try_from(scene_payloads.len()).map_err(value)?;
                let mut parsed = crate::scene3d::parse(
                    *id,
                    &candidate.inputs,
                    &candidate.scene_commands,
                    [self.width, self.height],
                    self.dpi,
                    u32::try_from(labels.len()).map_err(value)?,
                    &mut *candidate.text.service_mut()?,
                )?;
                if let Some(consumed) = candidate.consumed.iter_mut().find(|c| c.id == parsed.id)
                    && parsed.clip[2] > 0
                    && parsed.clip[3] > 0
                {
                    consumed.domains = consumed.domains.union(parsed.consumed).union(
                        matplotlib_gx_core::model::figure::Domains::one(
                            matplotlib_gx_core::model::figure::Domain::Camera,
                        ),
                    );
                }
                items.push(FigureItem {
                    primitive: FigurePrimitive::Scene3d(index),
                    clip: *clipping,
                });
                for label in parsed.labels.drain(..) {
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Text(label.id),
                        clip: None,
                    });
                    labels.push(label);
                }
                scene_payloads.push(parsed);
                continue;
            }
            let crate::composition::FrameEntry::Item(d) = entry else {
                unreachable!()
            };
            let d = d.clone();
            let kind: String = required(&d, "kind")?.extract()?;
            let clipping = clip(&d)?;
            match kind.as_str() {
                "rect" => {
                    let bounds: [f64; 4] = required(&d, "bounds")?.extract()?;
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Rect(FigureRect {
                            bounds,
                            color: rgba(&d)?,
                        }),
                        clip: clipping,
                    });
                }
                "line" => {
                    let id: u64 = required(&d, "id")?.extract()?;
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let line = lines
                        .ok_or_else(|| value("line requires a LineSession"))?
                        .store
                        .get(id)
                        .map_err(runtime)?;
                    let view = LineView::from_ranges(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                        self.dpi,
                    )
                    .map_err(value)?;
                    let index = u32::try_from(sources.len()).map_err(value)?;
                    sources.push((true, user_specs.len()));
                    let cap: String = required(&d, "cap")?.extract()?;
                    let join: String = required(&d, "join")?.extract()?;
                    use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineJoin};
                    let appearance = LineAppearance {
                        cap: match cap.as_str() {
                            "butt" => LineCap::Butt,
                            "round" => LineCap::Round,
                            "projecting" => LineCap::Square,
                            _ => return Err(value("unsupported cap")),
                        },
                        join: match join.as_str() {
                            "miter" => LineJoin::Miter,
                            "round" => LineJoin::Round,
                            "bevel" => LineJoin::Bevel,
                            _ => return Err(value("unsupported join")),
                        },
                        miter_limit: 4.0,
                    };
                    let dash = d
                        .get_item("dash")?
                        .map(|payload| -> PyResult<_> {
                            let (offset, pattern): (f64, Vec<f64>) = payload.extract()?;
                            matplotlib_gx_core::render::primitives::stroke::LineDash::new(
                                &pattern,
                                offset,
                                appearance.cap,
                                appearance.join,
                                appearance.miter_limit,
                            )
                            .map(|dash| dash.with_device_limits())
                            .map_err(value)
                        })
                        .transpose()?;
                    user_specs.push((line, view, appearance, dash));
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Stroke(index),
                        clip: clipping,
                    });
                }
                "stroke" => {
                    let xy: Vec<[f64; 2]> = required(&d, "xy")?.extract()?;
                    let color = rgba(&d)?;
                    let width: f64 = required(&d, "width")?.extract()?;
                    let index = u32::try_from(sources.len()).map_err(value)?;
                    sources.push((false, decorations.len()));
                    decorations.push((xy, color, width));
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Stroke(index),
                        clip: clipping,
                    });
                }
                #[cfg(feature = "render")]
                "marker" => {
                    use matplotlib_gx_core::{
                        render::chart::figure::FigureMarker, solve::LinearTransform,
                    };
                    let collections = collection_authority
                        .as_ref()
                        .ok_or_else(|| value("missing collection authority"))?;
                    let id: u64 = required(&d, "id")?.extract()?;
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let transform = LinearTransform::new(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                    )
                    .map_err(value)?;
                    let index = u32::try_from(marker_requests.len()).map_err(value)?;
                    marker_requests.push(FigureMarker {
                        handle: collections.handle(id)?,
                        transform,
                    });
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Marker(index),
                        clip: clipping,
                    });
                }
                "fill" => {
                    use matplotlib_gx_core::{
                        render::chart::figure::FigureFill, solve::LinearTransform,
                    };
                    let fills = fill_authority
                        .as_ref()
                        .ok_or_else(|| value("missing fill authority"))?;
                    let id: u64 = required(&d, "id")?.extract()?;
                    if !used_fills.insert(id) {
                        return Err(value("duplicate fill collection"));
                    }
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let transform = LinearTransform::new(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                    )
                    .map_err(value)?;
                    for &handle in fills.handles(id)? {
                        let index = u32::try_from(fill_requests.len()).map_err(value)?;
                        fill_requests.push(FigureFill { handle, transform });
                        items.push(FigureItem {
                            primitive: FigurePrimitive::Fill(index),
                            clip: clipping,
                        });
                    }
                }
                "image" => {
                    use matplotlib_gx_core::{
                        render::{chart::figure::FigureImage, primitives::image::ImageDraw},
                        solve::LinearTransform,
                    };
                    let images = image_authority
                        .as_ref()
                        .ok_or_else(|| value("missing image authority"))?;
                    let id: u64 = required(&d, "id")?.extract()?;
                    let ranges: [f64; 4] = required(&d, "ranges")?.extract()?;
                    let extent: [f64; 4] = required(&d, "extent")?.extract()?;
                    let alpha: f32 = required(&d, "alpha")?.extract()?;
                    let transform = LinearTransform::new(
                        [ranges[0], ranges[1]],
                        [ranges[2], ranges[3]],
                        [f64::from(self.width), f64::from(self.height)],
                    )
                    .map_err(value)?;
                    let index = u32::try_from(image_requests.len()).map_err(value)?;
                    image_requests.push(FigureImage {
                        handle: images.handle(id)?,
                        draw: ImageDraw {
                            extent,
                            alpha,
                            clip: None,
                        },
                        transform,
                    });
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Image(index),
                        clip: clipping,
                    });
                }
                "scene3d" => return Err(value("scene kind changed after input capture")),
                "scientific_text" => {
                    let parsed = self.parse_scientific_labels(
                        &d,
                        u32::try_from(labels.len()).map_err(value)?,
                        &candidate.text,
                    )?;
                    for label in parsed {
                        items.push(FigureItem {
                            primitive: FigurePrimitive::Text(label.id),
                            clip: clipping,
                        });
                        labels.push(label);
                    }
                    for rule in self.parse_scientific_rules(&d)? {
                        let index = u32::try_from(sources.len()).map_err(value)?;
                        sources.push((false, decorations.len()));
                        decorations.push(rule);
                        items.push(FigureItem {
                            primitive: FigurePrimitive::Stroke(index),
                            clip: clipping,
                        });
                    }
                }
                "text" => {
                    let label = self.parse_label(
                        &d,
                        u32::try_from(labels.len()).map_err(value)?,
                        &candidate.text,
                    )?;
                    items.push(FigureItem {
                        primitive: FigurePrimitive::Text(label.id),
                        clip: clipping,
                    });
                    labels.push(label);
                }
                _ => return Err(value(format!("unsupported descriptor {kind}"))),
            }
        }
        let user_ids: Vec<_> = user_specs.iter().map(|(line, _, _, _)| line.id()).collect();
        self.decorations.sync(decorations, &user_ids)?;
        let retired_decorations = self.decorations.take_retired();
        let decoration_models = self.decorations.lines();
        let display = LineView::from_ranges(
            [0., f64::from(self.width)],
            [0., f64::from(self.height)],
            [f64::from(self.width), f64::from(self.height)],
            self.dpi,
        )
        .map_err(value)?;
        let requests: Vec<_> = sources
            .iter()
            .map(|(user, index)| {
                let (line, view, appearance, dash) = if *user {
                    user_specs[*index]
                } else {
                    (
                        &decoration_models[*index],
                        display,
                        LineAppearance::default(),
                        None,
                    )
                };
                LineRenderRequest {
                    line,
                    view,
                    appearance,
                    dash,
                }
            })
            .collect();
        let renderer = self
            .renderer
            .as_mut()
            .ok_or_else(|| runtime("target not configured"))?;
        for id in retired_decorations {
            renderer.remove_line(id);
        }
        let mut retained: std::collections::HashSet<_> = user_ids.iter().copied().collect();
        let has_2d = candidate.live.values().any(|v| {
            v.kind == matplotlib_gx_core::render::chart::composition::ViewKind::Cartesian2d
        });
        for id in &self.user_ids {
            if has_2d && lines.is_some_and(|session| session.store.get(id.value()).is_ok()) {
                retained.insert(*id);
            } else if !retained.contains(id) {
                renderer.remove_line(*id);
            }
        }
        self.text_resources.prepare(renderer, &labels)?;
        // Retained models keep revisions even when a later native prepare fails.
        self.user_ids = retained.into_iter().collect();
        let frame = FigureFrame {
            strokes: &requests,
            labels: &labels,
            items: &items,
        };
        let mut service = candidate.text.service_mut()?;
        let resources = matplotlib_gx_core::render::chart::figure::FigureResources {
            images: image_authority.as_ref().map(|images| {
                matplotlib_gx_core::render::chart::figure::FigureImages {
                    scene: &images.scene,
                    requests: &image_requests,
                }
            }),
            #[cfg(feature = "render")]
            markers: collection_authority.as_ref().map(|collections| {
                matplotlib_gx_core::render::chart::figure::FigureMarkers {
                    scene: &collections.scene,
                    requests: &marker_requests,
                }
            }),
            fills: fill_authority.as_ref().map(|fills| {
                matplotlib_gx_core::render::chart::figure::FigureFills {
                    scene: &fills.scene,
                    requests: &fill_requests,
                }
            }),
            ..Default::default()
        };
        let ids: Vec<_> = scene_payloads.iter().map(|p| p.id).collect();
        let mut lease = crate::composition_scene::SceneLease::new(
            &mut self.composition.scenes,
            &ids,
            renderer,
        )?;
        let scenes3d = lease.requests(&mut scene_payloads);
        let resources = matplotlib_gx_core::render::backends::composition::CompositionResources {
            figure: resources,
            scenes3d,
        };
        // Validate and reserve acceptance before native preparation/submission.
        // No Python callback runs while this exclusive input borrow is held.
        // Dropping the guard on failure/defer leaves every pending stamp intact.
        let figure = self.composition.session.clone();
        let mut input_state = figure
            .try_borrow_mut()
            .map_err(|_| value("Figure session already borrowed"))?;
        input_state.ensure_open()?;
        // Hidden entries also belong to the accepted live registry. A callback
        // may have retired/reused a slot while decoding a visible declaration.
        for entry in candidate.live.values() {
            input_state.inputs.input(entry.id).map_err(value)?;
        }
        let accepted_input_revision = candidate.inputs.revision().value();
        let input_acceptance = input_state
            .inputs
            .prepare_accept(&candidate.inputs, &candidate.consumed)
            .map_err(value)?;
        #[cfg(feature = "window")]
        let result = if let Some(surface) = self.surface.as_mut() {
            renderer.draw_composition_on_surface(surface, frame, &mut service, resources)
        } else {
            renderer
                .draw_composition_frame(frame, &mut service, resources)
                .map(Some)
        };
        #[cfg(not(feature = "window"))]
        let result = renderer
            .draw_composition_frame(frame, &mut service, resources)
            .map(Some);
        let receipt = match result {
            Ok(receipt) => receipt,
            Err(matplotlib_gx_core::render::RenderError::FrameBusy) => None,
            Err(error) => return Err(runtime(error)),
        };
        let Some(receipt) = receipt else {
            let result = PyDict::new(py);
            result.set_item("submitted", false)?;
            result.set_item("submissions", 0)?;
            return Ok(result);
        };
        if receipt.resident.is_some_and(|r| !r.published) {
            self.valid = false;
            return Err(runtime(format!(
                "resident text frame did not publish: {:?}",
                receipt.resident
            )));
        }
        lease.commit();
        drop(lease);
        input_acceptance.commit();
        drop(input_state);
        drop(service);
        let active_count = candidate.active_count;
        self.composition.accept(candidate);
        self.valid = true;
        self.frame_count += 1;
        let result = PyDict::new(py);
        result.set_item("submitted", true)?;
        result.set_item("accepted_revision", self.composition.revision)?;
        result.set_item("accepted_input_revision", accepted_input_revision)?;
        result.set_item(
            "accepted_font_generation",
            self.composition.accepted_font_generation,
        )?;
        result.set_item("live_view_count", self.composition.live.len())?;
        result.set_item("active_view_count", active_count)?;
        let scene_rows = PyList::empty(py);
        let mut geometry = 0;
        let mut camera = 0;
        let mut indices = 0;
        let mut objects = 0;
        for ((id, scene), payload) in ids.iter().zip(&receipt.scenes3d).zip(&scene_payloads) {
            let row = PyDict::new(py);
            row.set_item("view_id", crate::composition::id_tuple(*id))?;
            row.set_item("matrix", payload.query.matrix)?;
            row.set_item("inverse_matrix", payload.query.inverse)?;
            row.set_item("view_basis", payload.query.basis)?;
            row.set_item("geometry_upload_bytes", scene.geometry_upload_bytes)?;
            row.set_item("camera_upload_bytes", scene.camera_upload_bytes)?;
            row.set_item("index_upload_bytes", scene.index_upload_bytes)?;
            row.set_item("object_count", scene.object_count)?;
            scene_rows.append(row)?;
            geometry += scene.geometry_upload_bytes;
            camera += scene.camera_upload_bytes;
            indices += scene.index_upload_bytes;
            objects += scene.object_count;
        }
        result.set_item("scenes3d", scene_rows)?;
        result.set_item("geometry_upload_bytes", geometry)?;
        result.set_item("camera_upload_bytes", camera)?;
        result.set_item("index_upload_bytes", indices)?;
        result.set_item("scene_object_count", objects)?;

        result.set_item("frame_count", self.frame_count)?;
        result.set_item("submissions", receipt.frame_submissions)?;
        result.set_item("render_passes", receipt.render_passes)?;
        result.set_item("command_buffers", receipt.command_buffers)?;
        result.set_item(
            "stroke_point_bytes",
            receipt.strokes.prepared.point_upload_bytes,
        )?;
        result.set_item(
            "stroke_points_scanned",
            receipt.strokes.prepared.data_point_scans,
        )?;
        #[cfg(feature = "render")]
        if let Some(markers) = receipt.markers {
            result.set_item("marker_point_bytes", markers.point_bytes)?;
            result.set_item("marker_points_scanned", markers.points_scanned)?;
            result.set_item("marker_upload_bytes", markers.upload_bytes())?;
            result.set_item("marker_draw_calls", markers.draws)?;
        }
        if let Some(images) = receipt.images {
            result.set_item("image_matrix_bytes", images.matrix_bytes)?;
            result.set_item("image_lut_bytes", images.lut_bytes)?;
            result.set_item("image_params_bytes", images.params_bytes)?;
            result.set_item("image_upload_bytes", images.upload_bytes())?;
            result.set_item("image_draw_calls", images.draws)?;
        }
        if let Some(fills) = receipt.fills {
            result.set_item("fill_geometry_bytes", fills.geometry_bytes)?;
            result.set_item("fill_parameter_bytes", fills.parameter_bytes)?;
            result.set_item("fill_draw_calls", fills.draws)?;
        }
        Ok(result)
    }
}
