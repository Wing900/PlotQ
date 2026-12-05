use crate::{
    scene::{Kind, Scene, marker_color, validate_points},
    types::*,
};
#[cfg(feature = "fill")]
use plotq_core::render::primitives::fill::{FillMesh, FillStyle as NativeFillStyle};
#[cfg(feature = "image")]
use plotq_core::render::primitives::image::*;
use plotq_core::{
    model::{LineData, LineUpdate},
    render::primitives::marker::*,
};
use std::collections::HashSet;
use winit::{event::MouseButton, keyboard::KeyCode};

#[derive(Default)]
pub(crate) struct Input {
    pub cursor: Option<[f64; 2]>,
    pub motion: [f64; 2],
    pub wheel: f64,
    pub mouse: HashSet<MouseButton>,
    pub keys: HashSet<KeyCode>,
}
impl Input {
    pub fn clear_frame(&mut self) {
        self.motion = [0., 0.];
        self.wheel = 0.;
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Update-only access to existing objects and current window input.
pub struct FrameCtx<'a> {
    pub(crate) scene: &'a mut Scene,
    pub(crate) input: &'a Input,
    pub(crate) view: &'a mut View,
    pub(crate) logical: [f64; 2],
    pub(crate) delta: f32,
    pub(crate) pan_applied: bool,
}
impl FrameCtx<'_> {
    /// Change global draw order without modifying geometry revisions.
    pub fn set_z_index(&mut self, id: impl Into<ObjectId>, z: i32) -> Result<(), AppError> {
        self.scene.set_z_index(id.into().0, z)
    }
    /// Change coordinate space; source model and handle remain unchanged.
    pub fn set_space(&mut self, id: impl Into<ObjectId>, space: Space) -> Result<(), AppError> {
        self.scene.set_space(id.into().0, space)
    }
    /// Set a top-left logical-pixel clip, independent of object coordinates.
    pub fn set_clip(
        &mut self,
        id: impl Into<ObjectId>,
        clip: Option<ClipRect>,
    ) -> Result<(), AppError> {
        self.scene.node_mut(id.into().0)?.clip = clip;
        Ok(())
    }
    /// Delete an object and invalidate its handle. Its ID is never reused.
    pub fn remove(&mut self, id: impl Into<ObjectId>) -> Result<(), AppError> {
        self.scene.remove(id.into().0)
    }
    /// Remove all objects, retaining renderer buffer capacity for reuse.
    pub fn clear(&mut self) -> Result<(), AppError> {
        self.scene.clear()
    }
    /// Replace line style while preserving the model and its data revision.
    pub fn set_line_style(&mut self, id: LineId, style: LineStyle) -> Result<(), AppError> {
        nonnegative(style.width)?;
        style.appearance.validate().map_err(AppError::backend)?;
        let Kind::Line {
            model,
            style: target,
        } = &mut self.scene.node_mut(id.0)?.kind
        else {
            return Err(wrong_kind());
        };
        model
            .commit(
                LineUpdate::new(model.revisions().commit)
                    .with_style(crate::scene::model_style(style)),
            )
            .map_err(AppError::backend)?;
        *target = style;
        Ok(())
    }
    /// Replace a line's finite vertices. Empty input clears its content.
    pub fn set_line(&mut self, id: LineId, points: &[[f64; 2]]) -> Result<(), AppError> {
        validate_points(points)?;
        let Kind::Line { model, .. } = &mut self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        model
            .commit(
                LineUpdate::new(model.revisions().commit)
                    .with_data(LineData::from_points(points.to_vec())),
            )
            .map(|_| ())
            .map_err(AppError::backend)
    }
    /// Replace finite scatter positions; diameter stays fixed in logical pixels.
    pub fn set_scatter(&mut self, id: ScatterId, points: &[[f64; 2]]) -> Result<(), AppError> {
        validate_points(points)?;
        let Kind::Scatter { handle, .. } = self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        self.scene
            .markers
            .set_positions(handle, points.to_vec())
            .map_err(AppError::backend)?;
        if let Kind::Scatter { count, .. } = &mut self.scene.node_mut(id.0)?.kind {
            *count = points.len();
        }
        Ok(())
    }
    /// Replace a simple exterior ring. Every call revalidates and triangulates.
    #[cfg(feature = "fill")]
    pub fn set_fill(&mut self, id: FillId, exterior: &[[f64; 2]]) -> Result<(), AppError> {
        let Kind::Polygon { handle, .. } = self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        let mesh = FillMesh::polygon(exterior).map_err(AppError::backend)?;
        self.scene
            .fills
            .set_mesh(handle, mesh)
            .map_err(AppError::backend)
    }
    /// Replace single-line content. Identical content keeps the existing layout.
    pub fn set_text(&mut self, id: TextId, text: &str) -> Result<(), AppError> {
        validate_text(text)?;
        let Kind::Text {
            content, shaped, ..
        } = &mut self.scene.node_mut(id.0)?.kind
        else {
            return Err(wrong_kind());
        };
        if content != text {
            content.clear();
            content.push_str(text);
            *shaped = None;
        }
        Ok(())
    }
    /// Set a text baseline position in its creation space.
    pub fn set_position(&mut self, id: TextId, position: [f64; 2]) -> Result<(), AppError> {
        validate_points(&[position])?;
        let Kind::Text {
            position: target, ..
        } = &mut self.scene.node_mut(id.0)?.kind
        else {
            return Err(wrong_kind());
        };
        *target = position;
        Ok(())
    }
    /// Replace all pixels of an image without changing its dimensions or extent.
    #[cfg(feature = "image")]
    pub fn set_image(&mut self, id: ImageId, pixels: &[u8]) -> Result<(), AppError> {
        let Kind::Image { width, height, .. } = self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        self.set_image_pixels(
            id,
            PixelRect {
                x: 0,
                y: 0,
                width,
                height,
            },
            pixels,
        )
    }
    /// Update a strictly in-bounds rectangle with packed straight RGBA8 pixels.
    #[cfg(feature = "image")]
    pub fn set_image_pixels(
        &mut self,
        id: ImageId,
        rect: PixelRect,
        bytes: &[u8],
    ) -> Result<(), AppError> {
        let Kind::Image {
            handle,
            width,
            height,
            ..
        } = self.scene.node_mut(id.0)?.kind
        else {
            return Err(wrong_kind());
        };
        let right = rect
            .x
            .checked_add(rect.width)
            .ok_or_else(|| AppError::input("image rectangle overflow"))?;
        let bottom = rect
            .y
            .checked_add(rect.height)
            .ok_or_else(|| AppError::input("image rectangle overflow"))?;
        if rect.width == 0 || rect.height == 0 || right > width || bottom > height {
            return Err(AppError::input(
                "image update rectangle is empty or out of bounds",
            ));
        }
        let expected = rect.width as usize * rect.height as usize * 4;
        if bytes.len() != expected {
            return Err(AppError::input("image update byte length mismatch"));
        }
        let premultiplied = premultiply(bytes);
        self.scene
            .images
            .update_region(
                handle,
                TexelRect {
                    x0: rect.x,
                    y0: rect.y,
                    x1: right,
                    y1: bottom,
                },
                ImageData::Rgba8(premultiplied),
            )
            .map_err(AppError::backend)?;
        Ok(())
    }
    /// Set [left, right, lower-y, upper-y] in the image's own coordinate space.
    #[cfg(feature = "image")]
    pub fn set_image_extent(&mut self, id: ImageId, extent: [f64; 4]) -> Result<(), AppError> {
        self.scene.set_image_extent(id.0, extent)
    }
    /// Hide or show an object without discarding its source data.
    pub fn set_visible(&mut self, id: impl Into<ObjectId>, visible: bool) -> Result<(), AppError> {
        self.scene.node_mut(id.into().0)?.visible = visible;
        Ok(())
    }
    /// Recolor line, scatter face, polygon or text. Images use pixel updates.
    pub fn set_color(&mut self, id: impl Into<ColoredId>, color: Color) -> Result<(), AppError> {
        let id = id.into().0;
        let node = self.scene.node_mut(id)?;
        match &mut node.kind {
            Kind::Path { model, style } => {
                let updated = LineStyle { color, ..*style };
                model
                    .commit(
                        plotq_core::model::PathUpdate::new(model.revisions().commit)
                            .with_style(crate::scene::model_style(updated)),
                    )
                    .map_err(AppError::backend)?;
                *style = updated;
            }
            Kind::Rect { color: target, .. } => *target = color,
            Kind::Three(object) => object.set_color(color)?,
            Kind::Line { model, style } => {
                let updated = LineStyle { color, ..*style };
                model
                    .commit(
                        LineUpdate::new(model.revisions().commit)
                            .with_style(crate::scene::model_style(updated)),
                    )
                    .map_err(AppError::backend)?;
                *style = updated;
            }
            Kind::Text { style, .. } => style.color = color,
            Kind::Scatter { handle, .. } => {
                let handle = *handle;
                self.scene
                    .markers
                    .set_style(handle, MarkerStyle::filled(marker_color(color)))
                    .map_err(AppError::backend)?;
                if let Kind::Scatter { style, .. } = &mut self.scene.node_mut(id)?.kind {
                    style.color = color;
                }
            }
            #[cfg(feature = "fill")]
            Kind::Polygon {
                handle,
                color: previous,
            } => {
                let handle = *handle;
                *previous = color;
                self.scene
                    .fills
                    .set_style(
                        handle,
                        NativeFillStyle {
                            color: color.0,
                            clip: None,
                        },
                    )
                    .map_err(AppError::backend)?;
            }
            #[cfg(feature = "image")]
            Kind::Image { .. } => return Err(wrong_kind()),
        }
        Ok(())
    }
    /// Seconds between update calls. First update is zero.
    pub fn dt(&self) -> f32 {
        self.delta
    }
    /// Current canvas width and height in logical pixels.
    pub fn viewport_size(&self) -> [f64; 2] {
        self.logical
    }
    /// Cursor position, or None when it is unknown or outside the window.
    pub fn mouse_pos(&self, space: Space) -> Option<[f64; 2]> {
        self.input.cursor.map(|p| match space {
            Space::Screen => p,
            Space::World => self.view.world(p, self.logical),
        })
    }
    /// Whether a mouse button is held while this window is focused.
    pub fn mouse_down(&self, button: MouseButton) -> bool {
        self.input.mouse.contains(&button)
    }
    /// Whether a physical keyboard key is held while this window is focused.
    pub fn key_down(&self, key: KeyCode) -> bool {
        self.input.keys.contains(&key)
    }
    /// Set an equal-scale World view, validating representable bounds.
    pub fn set_view(&mut self, center: [f64; 2], height: f64) -> Result<(), AppError> {
        let view = View { center, height }.validate()?;
        let half_x = height * self.logical[0] / self.logical[1] * 0.5;
        plotq_core::solve::LinearTransform::new(
            [center[0] - half_x, center[0] + half_x],
            [center[1] - height * 0.5, center[1] + height * 0.5],
            self.logical,
        )
        .map_err(AppError::backend)?;
        *self.view = view;
        Ok(())
    }
    /// Apply left-button drag and cursor-centered wheel zoom once per update.
    pub fn default_pan_zoom(&mut self) -> Result<(), AppError> {
        if self.pan_applied {
            return Ok(());
        }
        self.pan_applied = true;
        let mut view = *self.view;
        if self.mouse_down(MouseButton::Left) {
            let units = view.height / self.logical[1];
            view.center[0] -= self.input.motion[0] * units;
            view.center[1] += self.input.motion[1] * units;
        }
        if let Some(cursor) = self.input.cursor {
            let before = view.world(cursor, self.logical);
            view.height *= (-self.input.wheel * 0.12).exp();
            let after = view.world(cursor, self.logical);
            for axis in 0..2 {
                view.center[axis] += before[axis] - after[axis];
            }
        }
        self.set_view(view.center, view.height)
    }
}
fn wrong_kind() -> AppError {
    AppError::handle("object handle has the wrong type")
}
pub(crate) fn nonnegative(value: f64) -> Result<(), AppError> {
    if value.is_finite() && value >= 0. {
        Ok(())
    } else {
        Err(AppError::input("size must be finite and nonnegative"))
    }
}

pub(crate) fn validate_text(text: &str) -> Result<(), AppError> {
    if text.contains(['\n', '\r']) {
        Err(AppError::unsupported(
            "first version supports single-line text only",
        ))
    } else {
        Ok(())
    }
}
#[cfg(feature = "image")]
pub(crate) fn premultiply(bytes: &[u8]) -> Vec<u8> {
    let mut result = bytes.to_vec();
    for pixel in result.chunks_exact_mut(4) {
        let alpha = u16::from(pixel[3]);
        for value in &mut pixel[..3] {
            *value = ((u16::from(*value) * alpha + 127) / 255) as u8;
        }
    }
    result
}
