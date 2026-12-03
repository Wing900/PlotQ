use crate::types::*;
use gx::model::{Line2D, LineData, LineUpdate};
use gx::render::backends::FigureSurface;
use gx::render::chart::figure::*;
use gx::render::primitives::text::{TextLabelId, resident::OverlayLabel};
use gx::render::primitives::{fill::*, image::*, marker::*};
use gx::render::{LineAppearance, LineRenderRequest, LineView, OffscreenRenderer};
use gx::solve::LinearTransform;
use gx::text::{ShapedText, TextService};
use matplotlib_gx_core as gx;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

pub(crate) enum Kind {
    Line {
        model: Line2D,
        style: LineStyle,
    },
    Scatter {
        handle: MarkerHandle,
        style: ScatterStyle,
        count: usize,
    },
    Polygon {
        handle: Option<FillHandle>,
        color: Color,
    },
    Text {
        slot: u32,
        style: TextStyle,
        content: String,
        shaped: Option<Arc<ShapedText>>,
    },
    Image {
        handle: ImageHandle,
        width: u32,
        height: u32,
        extent: [f64; 4],
        ready: bool,
    },
}
pub(crate) struct Node {
    pub z: i32,
    pub space: Space,
    pub visible: bool,
    pub kind: Kind,
}
pub(crate) struct Scene {
    pub owner: u64,
    pub nodes: Vec<Node>,
    pub markers: MarkerScene,
    pub fills: FillScene,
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
            .map_err(|_| AppError::new("canvas identity exhausted"))?;
        Ok(Self {
            owner,
            nodes: Vec::new(),
            markers: MarkerScene::new(),
            fills: FillScene::new(),
            images: ImageScene::new(),
            text_count: 0,
            order: Vec::new(),
            scale: 0.,
        })
    }
    pub fn push(&mut self, kind: Kind, z: i32, space: Space) -> Result<Identity, AppError> {
        u32::try_from(self.nodes.len()).map_err(AppError::backend)?;
        let id = Identity {
            owner: self.owner,
            index: self.nodes.len(),
        };
        self.nodes.push(Node {
            z,
            space,
            visible: true,
            kind,
        });
        Ok(id)
    }
    pub fn node_mut(&mut self, id: Identity) -> Result<&mut Node, AppError> {
        if id.owner != self.owner {
            return Err(AppError::new("handle belongs to another canvas"));
        }
        self.nodes
            .get_mut(id.index)
            .ok_or_else(|| AppError::new("invalid object handle"))
    }
    pub fn finish_setup(&mut self) {
        self.order = (0..self.nodes.len()).collect();
        self.order
            .sort_unstable_by_key(|&index| (self.nodes[index].z, index));
    }
    pub fn sync_scale(&mut self, scale: f64) -> Result<(), AppError> {
        if self.scale == scale {
            return Ok(());
        }
        for node in &mut self.nodes {
            match &mut node.kind {
                Kind::Scatter { handle, style, .. } => self
                    .markers
                    .set_geometry(
                        *handle,
                        MarkerGeometry {
                            shape: MarkerShape::Circle,
                            size: style.size * style.size,
                            dpi: 72. * scale,
                        },
                    )
                    .map_err(AppError::backend)?,
                Kind::Text { shaped, .. } => *shaped = None,
                _ => {}
            }
        }
        self.scale = scale;
        Ok(())
    }
    pub fn draw(
        &mut self,
        renderer: &mut OffscreenRenderer,
        surface: &mut FigureSurface,
        service: &mut TextService,
        view: View,
        size: [u32; 2],
        scale: f64,
    ) -> Result<bool, AppError> {
        self.sync_scale(scale)?;
        if self.text_count > 0 && renderer.resident_text().is_none() {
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
        // Store logical widths at the public boundary; core takes points at this DPI.
        for node in &mut self.nodes {
            if let Kind::Line { model, style } = &mut node.kind {
                let desired = gx::model::LineStyle {
                    width_points: style.width,
                    color: style.color.0.map(|v| f32::from(v) / 255.),
                    visible: true,
                };
                if model.style() != desired {
                    model
                        .commit(LineUpdate::new(model.revisions().commit).with_style(desired))
                        .map_err(AppError::backend)?;
                }
            }
        }
        let mut strokes = Vec::new();
        let mut markers = Vec::new();
        let mut fills = Vec::new();
        let mut images = Vec::new();
        let mut labels = Vec::new();
        let mut items = Vec::new();
        // Shape text before borrowing the immutable line models into the frame.
        for &index in &self.order {
            let node = &mut self.nodes[index];
            if !node.visible {
                continue;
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
        for &index in &self.order {
            let node = &self.nodes[index];
            if !node.visible {
                continue;
            }
            let transform = match node.space {
                Space::World => world,
                Space::Screen => screen,
            };
            let primitive = match &node.kind {
                Kind::Line { model, .. } => {
                    if model.data().points().is_empty() {
                        continue;
                    }
                    let slot = strokes.len() as u32;
                    strokes.push(LineRenderRequest {
                        line: model,
                        view: LineView::new(transform, 72. * scale).map_err(AppError::backend)?,
                        appearance: LineAppearance::default(),
                        dash: None,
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
                Kind::Polygon { handle, .. } => {
                    let Some(handle) = handle else {
                        continue;
                    };
                    let slot = fills.len() as u32;
                    fills.push(FigureFill {
                        handle: *handle,
                        transform,
                    });
                    FigurePrimitive::Fill(slot)
                }
                Kind::Image {
                    handle,
                    extent,
                    ready,
                    ..
                } => {
                    if !ready {
                        continue;
                    }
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
                    style,
                    shaped,
                    content,
                } => {
                    if content.is_empty() {
                        continue;
                    }
                    let shaped = shaped
                        .as_ref()
                        .ok_or_else(|| AppError::new("missing text layout"))?;
                    let p = transform.map(style.position).map_err(AppError::backend)?;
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
                clip: None,
            });
        }
        renderer
            .draw_figure_on_surface(
                surface,
                FigureFrame {
                    strokes: &strokes,
                    labels: &labels,
                    items: &items,
                },
                service,
                FigureResources {
                    markers: Some(FigureMarkers {
                        scene: &self.markers,
                        requests: &markers,
                    }),
                    fills: Some(FigureFills {
                        scene: &self.fills,
                        requests: &fills,
                    }),
                    images: Some(FigureImages {
                        scene: &self.images,
                        requests: &images,
                    }),
                    ..Default::default()
                },
            )
            .map(|receipt| receipt.is_some())
            .map_err(AppError::backend)
    }
}

pub(crate) fn validate_points(points: &[[f64; 2]]) -> Result<(), AppError> {
    if points.iter().flatten().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(AppError::new("coordinates must be finite"))
    }
}

pub(crate) fn marker_color(color: Color) -> MarkerColor {
    let [r, g, b, a] = color.0;
    MarkerColor::new(r, g, b, a)
}
pub(crate) fn empty_line(index: usize, style: LineStyle) -> Result<Line2D, AppError> {
    Line2D::new(
        gx::model::LineId::new(index as u64 + 1),
        LineData::default(),
        gx::model::LineStyle {
            width_points: style.width,
            color: style.color.0.map(|v| f32::from(v) / 255.),
            visible: true,
        },
    )
    .map_err(AppError::backend)
}
