use crate::{
    scene::{Kind, Scene, empty_line, marker_color, validate_points},
    types::*,
};
use matplotlib_gx_core::{
    model::{LineData, LineUpdate},
    render::primitives::{fill::*, image::*, marker::*},
};
use std::collections::HashSet;
use winit::{event::MouseButton, keyboard::KeyCode};

/// Setup-only access. Its constructor is private; it cannot be obtained from FrameCtx.
pub struct InitCtx<'a> {
    pub(crate) scene: &'a mut Scene,
}
impl InitCtx<'_> {
    /// Add an initially empty line, with explicit layer and coordinate space.
    pub fn add_line(&mut self, style: LineStyle, z: i32, space: Space) -> Result<LineId, AppError> {
        nonnegative(style.width)?;
        let model = empty_line(self.scene.nodes.len(), style)?;
        self.scene
            .push(Kind::Line { model, style }, z, space)
            .map(LineId)
    }
    /// Add an initially empty collection of circular points.
    pub fn add_scatter(
        &mut self,
        style: ScatterStyle,
        z: i32,
        space: Space,
    ) -> Result<ScatterId, AppError> {
        nonnegative(style.size)?;
        if !(style.size * style.size).is_finite() {
            return Err(AppError::new("scatter diameter too large"));
        }
        let handle = self
            .scene
            .markers
            .insert(
                Vec::new(),
                MarkerGeometry {
                    shape: MarkerShape::Circle,
                    size: style.size * style.size,
                    dpi: 72.,
                },
                MarkerStyle::filled(marker_color(style.color)),
            )
            .map_err(AppError::backend)?;
        self.scene
            .push(
                Kind::Scatter {
                    handle,
                    style,
                    count: 0,
                },
                z,
                space,
            )
            .map(ScatterId)
    }
    /// Add an empty simple-ring polygon. Geometry is installed by set_polygon.
    pub fn add_polygon(
        &mut self,
        style: PolygonStyle,
        z: i32,
        space: Space,
    ) -> Result<PolygonId, AppError> {
        self.scene
            .push(
                Kind::Polygon {
                    handle: None,
                    color: style.color,
                },
                z,
                space,
            )
            .map(PolygonId)
    }
    /// Add empty text. Uses the bundled Latin font unless App::fonts supplies a manifest.
    pub fn add_text(&mut self, style: TextStyle, z: i32, space: Space) -> Result<TextId, AppError> {
        validate_points(&[style.position])?;
        if !style.size.is_finite() || style.size <= 0. {
            return Err(AppError::new("font size must be positive and finite"));
        }
        let slot = self.scene.text_count;
        let next = slot
            .checked_add(1)
            .ok_or_else(|| AppError::new("too many text objects"))?;
        let id = self
            .scene
            .push(
                Kind::Text {
                    slot,
                    style,
                    content: String::new(),
                    shaped: None,
                },
                z,
                space,
            )
            .map(TextId)?;
        self.scene.text_count = next;
        Ok(id)
    }
    /// Add transparent RGBA8 storage. Initial extent is [0,width] by [0,height] in its space.
    pub fn add_image(
        &mut self,
        width: u32,
        height: u32,
        _format: ImageFormat,
        z: i32,
        space: Space,
    ) -> Result<ImageId, AppError> {
        let length = (width as usize)
            .checked_mul(height as usize)
            .and_then(|v| v.checked_mul(4))
            .filter(|v| *v > 0 && *v <= 256 * 1024 * 1024)
            .ok_or_else(|| AppError::new("invalid image dimensions or image exceeds 256 MiB"))?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(length).map_err(AppError::backend)?;
        bytes.resize(length, 0);
        let lut = LutSpec::from_packed(2, vec![0; 20])
            .ok_or_else(|| AppError::new("invalid internal image LUT"))?;
        let handle = self
            .scene
            .images
            .insert(
                (height, width),
                ImageData::Rgba8(bytes),
                ImageStyle {
                    vmin: 0.,
                    vmax: 1.,
                    clip: false,
                    interp: InterpMode::Nearest,
                    // Screen mapping inverts Y; origin must track that inversion.
                    origin: match space {
                        Space::World => Origin::Upper,
                        Space::Screen => Origin::Lower,
                    },
                    lut,
                },
            )
            .map_err(AppError::backend)?;
        self.scene
            .push(
                Kind::Image {
                    handle,
                    width,
                    height,
                    extent: [0., f64::from(width), 0., f64::from(height)],
                    ready: false,
                },
                z,
                space,
            )
            .map(ImageId)
    }
}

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
    pub fn set_polygon(&mut self, id: PolygonId, exterior: &[[f64; 2]]) -> Result<(), AppError> {
        let Kind::Polygon { handle, color } = self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        let mesh = FillMesh::polygon(exterior).map_err(AppError::backend)?;
        if let Some(handle) = handle {
            self.scene
                .fills
                .set_mesh(handle, mesh)
                .map_err(AppError::backend)?;
        } else {
            let handle = self
                .scene
                .fills
                .insert(
                    mesh,
                    FillStyle {
                        color: color.0,
                        clip: None,
                    },
                )
                .map_err(AppError::backend)?;
            if let Kind::Polygon { handle: slot, .. } = &mut self.scene.node_mut(id.0)?.kind {
                *slot = Some(handle);
            }
        }
        Ok(())
    }
    /// Replace single-line content. Identical content keeps the existing layout.
    pub fn set_text(&mut self, id: TextId, text: &str) -> Result<(), AppError> {
        if text.contains(['\n', '\r']) {
            return Err(AppError::new(
                "first version supports single-line text only",
            ));
        }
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
        let Kind::Text { style, .. } = &mut self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        style.position = position;
        Ok(())
    }
    /// Update a strictly in-bounds rectangle with packed straight RGBA8 pixels.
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
            .ok_or_else(|| AppError::new("image rectangle overflow"))?;
        let bottom = rect
            .y
            .checked_add(rect.height)
            .ok_or_else(|| AppError::new("image rectangle overflow"))?;
        if rect.width == 0 || rect.height == 0 || right > width || bottom > height {
            return Err(AppError::new(
                "image update rectangle is empty or out of bounds",
            ));
        }
        let expected = rect.width as usize * rect.height as usize * 4;
        if bytes.len() != expected {
            return Err(AppError::new("image update byte length mismatch"));
        }
        let mut premultiplied = bytes.to_vec();
        for pixel in premultiplied.chunks_exact_mut(4) {
            let alpha = u16::from(pixel[3]);
            for value in &mut pixel[..3] {
                *value = ((u16::from(*value) * alpha + 127) / 255) as u8;
            }
        }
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
        if let Kind::Image { ready, .. } = &mut self.scene.node_mut(id.0)?.kind {
            *ready = true;
        }
        Ok(())
    }
    /// Set [left, right, lower-y, upper-y] in the image's own coordinate space.
    pub fn set_image_extent(&mut self, id: ImageId, extent: [f64; 4]) -> Result<(), AppError> {
        if !extent.iter().all(|v| v.is_finite()) || extent[0] >= extent[1] || extent[2] >= extent[3]
        {
            return Err(AppError::new(
                "image extent requires finite increasing bounds",
            ));
        }
        let Kind::Image { extent: target, .. } = &mut self.scene.node_mut(id.0)?.kind else {
            return Err(wrong_kind());
        };
        *target = extent;
        Ok(())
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
            Kind::Line { style, .. } => style.color = color,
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
            Kind::Polygon {
                handle,
                color: previous,
            } => {
                let handle = *handle;
                *previous = color;
                if let Some(handle) = handle {
                    self.scene
                        .fills
                        .set_style(
                            handle,
                            FillStyle {
                                color: color.0,
                                clip: None,
                            },
                        )
                        .map_err(AppError::backend)?;
                }
            }
            Kind::Image { .. } => return Err(wrong_kind()),
        }
        Ok(())
    }
    /// Seconds between update calls. First update is zero.
    pub fn dt(&self) -> f32 {
        self.delta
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
        matplotlib_gx_core::solve::LinearTransform::new(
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
    AppError::new("object handle has the wrong type")
}
fn nonnegative(value: f64) -> Result<(), AppError> {
    if value.is_finite() && value >= 0. {
        Ok(())
    } else {
        Err(AppError::new("size must be finite and nonnegative"))
    }
}
