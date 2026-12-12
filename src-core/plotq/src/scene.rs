use crate::types::*;
use gx::model::{Line2D, LineData};
use gx::render::backends::FigureSurface;
use gx::render::chart::figure::*;
#[cfg(feature = "fill")]
use gx::render::primitives::fill::{FillHandle, FillScene};
#[cfg(feature = "image")]
use gx::render::primitives::image::*;
use gx::render::primitives::marker::*;
use gx::render::primitives::text::{TextLabelId, resident::OverlayLabel};
use gx::render::{LineRenderRequest, LineView, OffscreenRenderer};
use gx::solve::LinearTransform;
use gx::text::{ShapedText, TextService};
use plotq_core as gx;
use std::collections::BTreeMap;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub(crate) enum Kind {
    Path {
        model: gx::model::Path2D,
        style: LineStyle,
    },
    Rect {
        corners: [[f64; 2]; 2],
        color: Color,
    },
    Three(Box<crate::native3d::Object3d>),
    Line {
        model: Line2D,
        style: LineStyle,
        preview: Option<Box<gx::solve::LinePreview>>,
        local: Option<([f64; 2], [f64; 2])>,
    },
    Scatter {
        handle: MarkerHandle,
        style: ScatterStyle,
        count: usize,
    },
    #[cfg(feature = "fill")]
    Polygon {
        handle: FillHandle,
        color: Color,
    },
    Text {
        slot: u32,
        position: [f64; 2],
        style: TextStyle,
        content: String,
        shaped: Option<Arc<ShapedText>>,
    },
    #[cfg(feature = "image")]
    Image {
        handle: ImageHandle,
        width: u32,
        height: u32,
        extent: [f64; 4],
    },
}
pub(crate) struct Node {
    pub z: i32,
    pub space: Space,
    pub visible: bool,
    pub clip: Option<ClipRect>,
    pub kind: Kind,
}
pub(crate) struct Scene {
    backdrop_z: Option<i32>,
    backdrop_key: Option<([u32; 2], f64, [f64; 2], f64)>,
    pub owner: u64,
    nodes: BTreeMap<usize, Node>,
    next_index: usize,
    order_dirty: bool,
    removed_lines: Vec<gx::model::LineId>,
    removed_paths: Vec<gx::model::PathId>,
    pub native: crate::native3d::Native3d,
    pub markers: MarkerScene,
    #[cfg(feature = "fill")]
    pub fills: FillScene,
    #[cfg(feature = "image")]
    pub images: ImageScene,
    pub text_count: u32,
    order: Vec<usize>,
    scale: f64,
}
impl Scene {
    pub fn new() -> Result<Self, AppError> {
        static OWNERS: AtomicU64 = AtomicU64::new(1);
        let owner = OWNERS
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|_| AppError::input("canvas identity exhausted"))?;
        Ok(Self {
            owner,
            backdrop_z: None,
            backdrop_key: None,
            nodes: BTreeMap::new(),
            next_index: 0,
            order_dirty: false,
            removed_lines: Vec::new(),
            removed_paths: Vec::new(),
            native: Default::default(),
            markers: MarkerScene::new(),
            #[cfg(feature = "fill")]
            fills: FillScene::new(),
            #[cfg(feature = "image")]
            images: ImageScene::new(),
            text_count: 0,
            order: Vec::new(),
            scale: 0.,
        })
    }
    pub fn next_index(&self) -> usize {
        self.next_index
    }
    pub fn push(&mut self, kind: Kind) -> Result<Identity, AppError> {
        u32::try_from(self.next_index).map_err(AppError::backend)?;
        let id = Identity {
            owner: self.owner,
            index: self.next_index,
        };
        self.next_index = self
            .next_index
            .checked_add(1)
            .ok_or_else(|| AppError::input("object ID exhausted"))?;
        self.nodes.insert(
            id.index,
            Node {
                z: 0,
                space: Space::World,
                visible: true,
                clip: None,
                kind,
            },
        );
        self.order_dirty = true;
        Ok(id)
    }
    pub fn cache_background(&mut self, through: Option<i32>) {
        if self.backdrop_z != through {
            self.backdrop_z = through;
            self.backdrop_key = None;
        }
    }
    pub fn node_mut(&mut self, id: Identity) -> Result<&mut Node, AppError> {
        if id.owner != self.owner {
            return Err(AppError::handle("handle belongs to another canvas"));
        }
        let node = self
            .nodes
            .get_mut(&id.index)
            .ok_or_else(|| AppError::handle("invalid or deleted object handle"))?;
        if self.backdrop_z.is_some_and(|z| node.z <= z) {
            self.backdrop_key = None;
        }
        Ok(node)
    }
    pub fn rebuild_order(&mut self) {
        self.backdrop_key = None;
        self.order = self.nodes.keys().copied().collect();
        self.order
            .sort_unstable_by_key(|&index| (self.nodes[&index].z, index));
        self.order_dirty = false;
    }
    pub(crate) fn update_scatter_style(
        &mut self,
        id: Identity,
        next: ScatterStyle,
    ) -> Result<(), AppError> {
        let Kind::Scatter { handle, style, .. } = self.node_mut(id)?.kind else {
            return Err(AppError::handle("handle is not a scatter"));
        };
        if style.size != next.size {
            // The first draw installs the actual window scale.
            let scale = if self.scale == 0. { 1. } else { self.scale };
            self.markers
                .set_geometry(handle, next.geometry(scale)?)
                .map_err(AppError::backend)?;
        }
        if style.color != next.color {
            self.markers
                .set_style(handle, MarkerStyle::filled(marker_color(next.color)))
                .map_err(AppError::backend)?;
        }
        if let Kind::Scatter { style, .. } = &mut self.node_mut(id)?.kind {
            *style = next;
        }
        Ok(())
    }
    pub fn sync_scale(&mut self, scale: f64) -> Result<(), AppError> {
        if self.scale == scale {
            return Ok(());
        }
        for node in self.nodes.values_mut() {
            match &mut node.kind {
                Kind::Scatter { handle, style, .. } => self
                    .markers
                    .set_geometry(*handle, style.geometry(scale)?)
                    .map_err(AppError::backend)?,
                Kind::Text { shaped, .. } => *shaped = None,
                _ => {}
            }
        }
        self.scale = scale;
        Ok(())
    }
    pub fn set_z_index(&mut self, id: Identity, z: i32) -> Result<(), AppError> {
        let node = self.node_mut(id)?;
        if node.z != z {
            node.z = z;
            self.order_dirty = true;
        }
        Ok(())
    }
    pub fn set_space(&mut self, id: Identity, space: Space) -> Result<(), AppError> {
        let node = self.node_mut(id)?;
        if matches!(node.kind, Kind::Three(_)) && space != Space::World {
            return Err(AppError::unsupported("3D objects require World space"));
        }
        if node.space == space {
            return Ok(());
        }
        #[cfg(feature = "image")]
        if let Kind::Image { handle, .. } = node.kind {
            let mut style = self
                .images
                .style(handle)
                .map_err(AppError::backend)?
                .clone();
            style.origin = match space {
                Space::World => Origin::Upper,
                Space::Screen => Origin::Lower,
            };
            self.images
                .set_style(handle, style)
                .map_err(AppError::backend)?;
        }
        self.node_mut(id)?.space = space;
        Ok(())
    }
    #[cfg(feature = "image")]
    pub fn set_image_extent(&mut self, id: Identity, extent: [f64; 4]) -> Result<(), AppError> {
        if !extent.iter().all(|v| v.is_finite()) || extent[0] >= extent[1] || extent[2] >= extent[3]
        {
            return Err(AppError::input(
                "image extent requires finite increasing bounds",
            ));
        }
        let Kind::Image { extent: target, .. } = &mut self.node_mut(id)?.kind else {
            return Err(AppError::handle("object is not an image"));
        };
        *target = extent;
        Ok(())
    }
    pub fn set_line_preview(&mut self, id: LineId, enabled: bool) -> Result<(), AppError> {
        let Kind::Line { model, preview, .. } = &mut self.node_mut(id.0)?.kind else {
            return Err(AppError::handle("expected a line"));
        };
        if enabled && preview.is_none() {
            // Scene indices are bounded by u32; the high bit belongs to preview geometry.
            let key = gx::model::LineId::new(model.id().value() | (1_u64 << 63));
            *preview = Some(Box::new(
                gx::solve::LinePreview::new(key).map_err(AppError::backend)?,
            ));
        } else if !enabled && let Some(old) = preview.take() {
            self.removed_lines.push(old.id());
        }
        Ok(())
    }
    pub fn remove(&mut self, id: Identity) -> Result<(), AppError> {
        self.node_mut(id)?;
        let node = self
            .nodes
            .get(&id.index)
            .ok_or_else(|| AppError::handle("deleted handle"))?;
        match &node.kind {
            Kind::Path { model, .. } => self.removed_paths.push(model.id()),
            Kind::Line { model, preview, .. } => {
                self.removed_lines.push(model.id());
                if let Some(preview) = preview {
                    self.removed_lines.push(preview.id());
                }
            }
            Kind::Scatter { handle, .. } => {
                self.markers.remove(*handle).map_err(AppError::backend)?
            }
            #[cfg(feature = "fill")]
            Kind::Polygon { handle, .. } => {
                self.fills.remove(*handle).map_err(AppError::backend)?
            }
            #[cfg(feature = "image")]
            Kind::Image { handle, .. } => self.images.remove(*handle).map_err(AppError::backend)?,
            _ => {}
        }
        self.nodes.remove(&id.index);
        self.order_dirty = true;
        Ok(())
    }
    pub fn clear(&mut self) -> Result<(), AppError> {
        let ids: Vec<_> = self.nodes.keys().copied().collect();
        for index in ids {
            self.remove(Identity {
                owner: self.owner,
                index,
            })?;
        }
        Ok(())
    }
    pub fn draw(
        &mut self,
        renderer: &mut OffscreenRenderer,
        surface: Option<&mut FigureSurface>,
        service: &mut TextService,
        view: View,
        size: [u32; 2],
        scale: f64,
    ) -> Result<Option<FigureFrameReceipt>, AppError> {
        self.draw_profiled(renderer, surface, service, view, size, scale, None)
    }
    pub(crate) fn draw_profiled(
        &mut self,
        renderer: &mut OffscreenRenderer,
        surface: Option<&mut FigureSurface>,
        service: &mut TextService,
        view: View,
        size: [u32; 2],
        scale: f64,
        _profile: Option<&mut Option<plotq_core::render::backends::composition::CompositionTiming>>,
    ) -> Result<Option<FigureFrameReceipt>, AppError> {
        for id in self.removed_lines.drain(..) {
            renderer.remove_line(id);
        }
        for id in self.removed_paths.drain(..) {
            renderer.remove_path(id);
        }
        if self.order_dirty {
            self.rebuild_order();
        }
        self.sync_scale(scale)?;
        // A single contiguous prefix keeps the original painter order. Avoid
        // retaining unbounded surfaces and keep mixed 3D frames on the full path.
        let key = (size, scale, view.center, view.height);
        let split = self
            .backdrop_z
            .filter(|_| {
                renderer.info().sample_count == 4
                    && u64::from(size[0]) * u64::from(size[1]) <= 128 * 1024 * 1024 / 16
                    && !self
                        .nodes
                        .values()
                        .any(|n| matches!(n.kind, Kind::Three(_)))
            })
            .map_or(0, |z| self.order.partition_point(|i| self.nodes[i].z <= z));
        let hit = split > 0 && self.backdrop_key == Some(key) && renderer.has_backdrop();
        let start = if hit { split } else { 0 };
        let mut groups = self
            .native
            .prepare(renderer, &self.nodes, &self.order, scale)?;
        if renderer.resident_text().is_none()
            && self.nodes.values().any(|node| {
                node.visible
                    && matches!(&node.kind, Kind::Text { content, .. } if !content.is_empty())
            })
        {
            renderer
                .init_resident_text(self.text_count, 512, 2048, 256)
                .map_err(AppError::backend)?;
        }
        let logical = [f64::from(size[0]) / scale, f64::from(size[1]) / scale];
        let extent = [f64::from(size[0]), f64::from(size[1])];
        let half_x = view.height * logical[0] / logical[1] * 0.5;
        let world = LinearTransform::new(
            [view.center[0] - half_x, view.center[0] + half_x],
            [
                view.center[1] - view.height * 0.5,
                view.center[1] + view.height * 0.5,
            ],
            extent,
        )
        .map_err(AppError::backend)?;
        let screen = LinearTransform::new([0., logical[0]], [logical[1], 0.], extent)
            .map_err(AppError::backend)?;
        let mut strokes = Vec::new();
        let mut paths = Vec::new();
        let mut markers = Vec::new();
        #[cfg(feature = "fill")]
        let mut fills = Vec::new();
        #[cfg(feature = "image")]
        let mut images = Vec::new();
        let mut labels = Vec::new();
        let mut items = Vec::new();
        // Prepare derived geometry and text before borrowing models into the frame.
        for &index in &self.order[start..] {
            let node = self
                .nodes
                .get_mut(&index)
                .ok_or_else(|| AppError::input("invalid internal draw order"))?;
            if !node.visible {
                continue;
            }
            if let Kind::Line {
                model,
                style,
                preview: Some(preview),
                local,
            } = &mut node.kind
                && style.dash.is_none()
            {
                let transform = match node.space {
                    Space::World => world,
                    Space::Screen => screen,
                };
                preview
                    .prepare(model, line_mapping(transform, *local)?)
                    .map_err(AppError::backend)?;
            }
            if let Kind::Text {
                style,
                content,
                shaped,
                ..
            } = &mut node.kind
            {
                if content.is_empty() {
                    continue;
                }
                if shaped.is_none() {
                    *shaped = Some(
                        service
                            .measure(
                                content,
                                gx::text::TextStyle {
                                    font_size_pt: style.size,
                                    dpi: 72. * scale,
                                    weight: 400,
                                    italic: false,
                                    wrap: gx::text::TextWrap::None,
                                },
                            )
                            .map_err(AppError::backend)?
                            .shaped,
                    );
                }
            }
        }
        let mut prefix = 0;
        for &index in &self.order[start..] {
            let node = self
                .nodes
                .get(&index)
                .ok_or_else(|| AppError::input("invalid internal draw order"))?;
            if !node.visible {
                continue;
            }
            let transform = match node.space {
                Space::World => world,
                Space::Screen => screen,
            };
            let primitive = match &node.kind {
                Kind::Three(_) => {
                    let Some(slot) = groups.iter().position(|g| g.first == index) else {
                        continue;
                    };
                    FigurePrimitive::Scene3d(slot as u32)
                }
                Kind::Path { model, style } => {
                    if model.data().is_empty() {
                        continue;
                    }
                    let slot = paths.len() as u32;
                    paths.push(gx::render::primitives::stroke::CurveRenderRequest {
                        path: model,
                        view: LineView::new(transform, 72. * scale).map_err(AppError::backend)?,
                        appearance: style.appearance,
                        tolerance: Default::default(),
                        limits: Default::default(),
                        dash: None,
                    });
                    FigurePrimitive::Path(slot)
                }
                Kind::Rect { corners, color } => {
                    let a = transform.map(corners[0]).map_err(AppError::backend)?;
                    let b = transform.map(corners[1]).map_err(AppError::backend)?;
                    FigurePrimitive::Rect(FigureRect {
                        bounds: [
                            a[0].min(b[0]),
                            a[1].min(b[1]),
                            a[0].max(b[0]),
                            a[1].max(b[1]),
                        ],
                        color: color.0.map(|v| f32::from(v) / 255.),
                    })
                }
                Kind::Line {
                    model,
                    style,
                    preview,
                    local,
                } => {
                    if model.data().points().is_empty() {
                        continue;
                    }
                    let slot = strokes.len() as u32;
                    strokes.push(LineRenderRequest {
                        line: preview
                            .as_ref()
                            .filter(|_| style.dash.is_none())
                            .and_then(|p| p.prepared())
                            .unwrap_or(model),
                        view: LineView::new(line_mapping(transform, *local)?, 72. * scale)
                            .map_err(AppError::backend)?,
                        appearance: style.appearance,
                        dash: style.resolved_dash()?,
                    });
                    FigurePrimitive::Stroke(slot)
                }
                Kind::Scatter { handle, count, .. } => {
                    if *count == 0 {
                        continue;
                    }
                    let slot = markers.len() as u32;
                    markers.push(FigureMarker {
                        handle: *handle,
                        transform,
                    });
                    FigurePrimitive::Marker(slot)
                }
                #[cfg(feature = "fill")]
                Kind::Polygon { handle, .. } => {
                    let slot = fills.len() as u32;
                    fills.push(FigureFill {
                        handle: *handle,
                        transform,
                    });
                    FigurePrimitive::Fill(slot)
                }
                #[cfg(feature = "image")]
                Kind::Image { handle, extent, .. } => {
                    let slot = images.len() as u32;
                    images.push(FigureImage {
                        handle: *handle,
                        transform,
                        draw: ImageDraw::new(*extent),
                    });
                    FigurePrimitive::Image(slot)
                }
                Kind::Text {
                    slot,
                    position,
                    style,
                    shaped,
                    content,
                } => {
                    if content.is_empty() {
                        continue;
                    }
                    let shaped = shaped
                        .as_ref()
                        .ok_or_else(|| AppError::input("missing text layout"))?;
                    let p = transform.map(*position).map_err(AppError::backend)?;
                    let id = TextLabelId::new(*slot, 0);
                    labels.push(OverlayLabel {
                        id,
                        shaped: Arc::clone(shaped),
                        pen_x: p[0],
                        baseline_y: p[1],
                        color: style.color.0,
                        clip: None,
                        painter_rank: items.len() as u32,
                        turn: 0,
                    });
                    FigurePrimitive::Text(id)
                }
            };
            items.push(FigureItem {
                primitive,
                clip: node
                    .clip
                    .map(|clip| clip.physical(size[1], scale))
                    .transpose()?,
            });
            if self.backdrop_z.is_some_and(|z| node.z <= z) {
                prefix = items.len();
            }
        }
        let mode = if hit {
            Some(0)
        } else if split > 0 && prefix > 0 {
            Some(prefix)
        } else {
            None
        };
        self.backdrop_key = None;
        renderer.set_backdrop(mode).map_err(AppError::backend)?;
        let frame = FigureFrame {
            strokes: &strokes,
            labels: &labels,
            items: &items,
        };
        let resources = gx::render::backends::composition::CompositionResources {
            scenes3d: self.native.views(&mut groups, size),
            figure: FigureResources {
                paths: &paths,
                markers: Some(FigureMarkers {
                    scene: &self.markers,
                    requests: &markers,
                }),
                #[cfg(feature = "fill")]
                fills: Some(FigureFills {
                    scene: &self.fills,
                    requests: &fills,
                }),
                #[cfg(feature = "image")]
                images: Some(FigureImages {
                    scene: &self.images,
                    requests: &images,
                }),
                ..Default::default()
            },
        };
        let receipt = match (surface, _profile) {
            (Some(surface), _) => {
                renderer.draw_composition_on_surface(surface, frame, service, resources)
            }
            #[cfg(feature = "video-diagnostics")]
            (None, Some(profile)) => renderer
                .draw_composition_stamped(frame, service, resources)
                .map(|(receipt, timing)| {
                    *profile = Some(timing);
                    Some(receipt)
                }),
            (None, _) => renderer
                .draw_composition_frame(frame, service, resources)
                .map(Some),
        }
        .map_err(AppError::backend)?;
        if receipt.is_some() {
            self.backdrop_key = mode.map(|_| key);
            self.native.commit(&groups, &mut self.nodes, scale);
        }
        Ok(receipt)
    }
}

fn line_mapping(
    view: LinearTransform,
    local: Option<([f64; 2], [f64; 2])>,
) -> Result<LinearTransform, AppError> {
    match local {
        None => Ok(view),
        Some((scale, offset)) => view
            .with_local_transform(scale, offset)
            .map_err(AppError::input),
    }
}

pub(crate) fn validate_points(points: &[[f64; 2]]) -> Result<(), AppError> {
    if points.iter().flatten().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(AppError::input("coordinates must be finite"))
    }
}

impl ScatterStyle {
    pub(crate) fn geometry(self, scale: f64) -> Result<MarkerGeometry, AppError> {
        crate::context::nonnegative(self.size)?;
        if !(self.size * self.size).is_finite() {
            return Err(AppError::input("scatter diameter too large"));
        }
        Ok(MarkerGeometry {
            shape: MarkerShape::Circle,
            size: self.size * self.size,
            dpi: 72. * scale,
        })
    }
}

impl TextStyle {
    pub(crate) fn validate_size(self) -> Result<(), AppError> {
        if !self.size.is_finite() || self.size <= 0. {
            return Err(AppError::input("font size must be positive and finite"));
        }
        Ok(())
    }
}

pub(crate) fn marker_color(color: Color) -> MarkerColor {
    let [r, g, b, a] = color.0;
    MarkerColor::new(r, g, b, a)
}
pub(crate) fn make_line(
    index: usize,
    points: &[[f64; 2]],
    style: LineStyle,
) -> Result<Line2D, AppError> {
    Line2D::new(
        gx::model::LineId::new(index as u64 + 1),
        LineData::from_points(points.to_vec()),
        model_style(style),
    )
    .map_err(AppError::backend)
}

pub(crate) fn model_style(style: LineStyle) -> gx::model::LineStyle {
    gx::model::LineStyle {
        width_points: style.width,
        color: style.color.0.map(|v| f32::from(v) / 255.),
        visible: true,
    }
}
