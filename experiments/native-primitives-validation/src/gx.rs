//! GX arm: build product objects from a [`Scene`] and drive one frame.
//!
//! Everything here goes through the product's public API: `MarkerScene`,
//! `FillScene`, `ImageScene`, `SceneFrame`, `SceneItem` and
//! `OffscreenRenderer`. No product algorithm is reimplemented.

use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::render::primitives::fill::{FillMesh, FillScene, FillStyle};
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
};
use matplotlib_gx_core::render::primitives::marker::{
    MarkerColor, MarkerDraw, MarkerGeometry, MarkerHandle, MarkerScene, MarkerShape, MarkerStyle,
};
use matplotlib_gx_core::render::{
    LineInstancing, OffscreenRenderer, RendererConfig, SceneFrame, SceneItem, StorageStrategy,
};
use matplotlib_gx_core::solve::LinearTransform;

use crate::scenes::{Kind, Rgba, Scene, Shape};

/// Product objects one scene owns, plus the frame order they draw in.
pub struct Built {
    /// Marker collections.
    pub markers: MarkerScene,
    /// Marker handles in painter order.
    pub marker_order: Vec<MarkerHandle>,
    /// Marker draws in the same order.
    pub marker_draws: Vec<MarkerDraw>,
    /// Fill entries.
    pub fills: FillScene,
    /// Images.
    pub images: ImageScene,
    /// Image handles in painter order.
    pub image_order: Vec<matplotlib_gx_core::render::primitives::image::ImageHandle>,
    /// Image draws in the same order.
    pub image_draws: Vec<ImageDraw>,
    /// Final painter order.
    pub order: Vec<SceneItem>,
    /// Data-to-display transform.
    pub view: LinearTransform,
}

fn shape_of(shape: Shape) -> MarkerShape {
    match shape {
        Shape::Circle => MarkerShape::Circle,
        Shape::Square => MarkerShape::Square,
        Shape::Triangle => MarkerShape::Triangle,
    }
}

fn colour_of(colour: Rgba) -> MarkerColor {
    MarkerColor::new(colour.0, colour.1, colour.2, colour.3)
}

/// The colormap the device receives, packed from the scene's shared rows.
///
/// `LutSpec` holds encoded-premultiplied bytes, so every straight row from
/// `scenes::shared_lut_rows` is multiplied by its own alpha here, once, at the
/// adapter boundary. The Agg arm consumes the same straight rows and applies
/// the same rule internally. Both arms therefore describe one colormap, and any
/// pixel difference is a rendering difference.
pub fn ramp_lut(_bins: u32) -> LutSpec {
    let mut data = Vec::with_capacity((crate::scenes::LUT_BINS as usize + 3) * 4);
    for row in crate::scenes::shared_lut_rows() {
        let alpha = u32::from(row[3]);
        for channel in &row[..3] {
            let premultiplied = (u32::from(*channel) * alpha + 127) / 255;
            data.push(premultiplied as u8);
        }
        data.push(alpha as u8);
    }
    LutSpec::from_packed(crate::scenes::LUT_BINS, data).unwrap_or_else(|| panic!("ramp lut"))
}

/// Build every product object a scene needs.
///
/// # Errors
///
/// The product's typed error when a scene entry is rejected.
pub fn build(scene: &Scene) -> Result<Built, Box<dyn std::error::Error>> {
    let mut markers = MarkerScene::new();
    let mut marker_order = Vec::new();
    let mut marker_draws = Vec::new();
    for layer in &scene.markers {
        let style = MarkerStyle {
            face: colour_of(layer.face),
            edge: colour_of(layer.edge),
            linewidth_points: layer.linewidth,
            alpha: 1.0,
        };
        let handle = markers.insert(
            layer.points.clone(),
            MarkerGeometry {
                shape: shape_of(layer.shape),
                size: layer.size,
                dpi: crate::DPI,
            },
            style,
        )?;
        marker_order.push(handle);
        marker_draws.push(MarkerDraw {
            clip: if scene.kind == Kind::Mixed {
                None
            } else {
                None
            },
        });
    }

    let mut fills = FillScene::new();
    let mut image_order = Vec::new();
    let mut image_draws = Vec::new();
    let mut images = ImageScene::new();
    let mut order = Vec::new();

    if let Some(image) = &scene.image {
        let handle = images.insert(
            (image.rows, image.cols),
            ImageData::Scalar(image.values.clone()),
            ImageStyle {
                vmin: image.vmin,
                vmax: image.vmax,
                clip: image.clip,
                interp: InterpMode::Nearest,
                origin: if image.upper {
                    Origin::Upper
                } else {
                    Origin::Lower
                },
                lut: ramp_lut(8),
            },
        )?;
        image_order.push(handle);
        image_draws.push(ImageDraw {
            extent: image.extent,
            clip: None,
            alpha: image.alpha as f32,
        });
    }

    // Painter order for the mixed frame: image, fills, markers, so the
    // primitives interleave exactly as the task book's X01 requires.
    if !image_order.is_empty() {
        order.push(SceneItem::Image(0));
    }
    for entry in &scene.fills {
        let mesh = FillMesh::polygon(&entry.ring)?;
        let handle = fills.insert(
            mesh,
            FillStyle {
                color: [entry.colour.0, entry.colour.1, entry.colour.2, entry.colour.3],
                clip: None,
            },
        )?;
        order.push(SceneItem::Fill(handle));
    }
    for handle in &marker_order {
        order.push(SceneItem::Marker(*handle));
    }

    let [xmin, xmax, ymin, ymax] = scene.view;
    let view = LinearTransform::new(
        [xmin, xmax],
        [ymin, ymax],
        [f64::from(crate::WIDTH), f64::from(crate::HEIGHT)],
    )?;

    Ok(Built {
        markers,
        marker_order,
        marker_draws,
        fills,
        images,
        image_order,
        image_draws,
        order,
        view,
    })
}

/// Borrow a frame over the built objects.
pub fn frame<'a>(built: &'a Built, order: &'a [SceneItem]) -> SceneFrame<'a> {
    let mut frame = SceneFrame::new(built.view, order);
    frame.markers = &built.markers;
    frame.marker_order = &built.marker_order;
    frame.marker_draws = &built.marker_draws;
    frame.fills = &built.fills;
    frame.images = &built.images;
    frame.image_order = &built.image_order;
    frame.image_draws = &built.image_draws;
    frame
}

/// Construct the product renderer at the task book's fixed target.
///
/// # Errors
///
/// The product's renderer error.
pub fn renderer(width: u32, height: u32, background: [u8; 4]) -> Result<OffscreenRenderer, String> {
    OffscreenRenderer::new(RendererConfig {
        storage: StorageStrategy::SharedArena,
        instancing: LineInstancing::On,
        ..RendererConfig::new(width, height, background)
    })
    .map_err(|error| format!("{error}"))
}

/// Build a clip rectangle in display pixels.
///
/// # Errors
///
/// The clip module's typed error.
pub fn clip(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<ClipRect, String> {
    ClipRect::from_display_pixels(x0, y0, x1, y1).map_err(|error| format!("{error}"))
}
