use std::fmt;

/// A validation, window or rendering failure, returned to the application's caller.
#[derive(Debug)]
pub struct AppError(pub(crate) String);
impl AppError {
    pub(crate) fn backend(error: impl fmt::Display) -> Self {
        Self(error.to_string())
    }
    /// Construct an application error, for example from a simulation failure.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}
impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for AppError {}

/// Coordinate system stored as object metadata; changing it preserves the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Space {
    /// Equal-scale mathematical coordinates, Y upwards.
    World,
    /// Logical pixels from the top-left corner, Y downwards.
    Screen,
}

/// Straight, encoded sRGB8 plus alpha. No implicit linear color conversion at this API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);
impl Color {
    /// Opaque black.
    pub const BLACK: Self = Self([0, 0, 0, 255]);
    /// Opaque white.
    pub const WHITE: Self = Self([255, 255, 255, 255]);
    /// Opaque blue.
    pub const BLUE: Self = Self([50, 110, 210, 255]);
    /// Opaque red.
    pub const RED: Self = Self([210, 60, 50, 255]);
    /// Construct straight RGBA8.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }
}

macro_rules! handles {
    ($($name:ident),+) => {$(
        #[doc = concat!("Opaque, canvas-owned ", stringify!($name), ".")]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name(pub(crate) Identity);
        impl From<$name> for ObjectId { fn from(id: $name) -> Self { Self(id.0) } }
    )+};
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Identity {
    pub owner: u64,
    pub index: usize,
}
/// Any object identity, accepted by visibility updates.
#[derive(Clone, Copy, Debug)]
pub struct ObjectId(pub(crate) Identity);
handles!(LineId, ScatterId, FillId, TextId, ImageId);
/// An object with a uniform color. Images are deliberately excluded.
#[derive(Clone, Copy, Debug)]
pub struct ColoredId(pub(crate) Identity);
macro_rules! colored { ($($name:ident),+) => {$(
    impl From<$name> for ColoredId { fn from(id: $name) -> Self { Self(id.0) } }
)+}; }
colored!(LineId, ScatterId, FillId, TextId);

/// A line's fixed logical-pixel width and color.
#[derive(Clone, Copy, Debug)]
pub struct LineStyle {
    pub(crate) width: f64,
    pub(crate) color: Color,
    pub(crate) appearance: matplotlib_gx_core::render::LineAppearance,
    pub(crate) dash: Option<matplotlib_gx_core::render::primitives::stroke::LineDash>,
}
impl Default for LineStyle {
    fn default() -> Self {
        Self {
            width: 1.,
            color: Color::BLACK,
            appearance: matplotlib_gx_core::render::LineAppearance::default(),
            dash: None,
        }
    }
}
impl LineStyle {
    /// Black, one logical pixel wide.
    pub fn new() -> Self {
        Self::default()
    }
    /// Set width in logical pixels. Validated when added.
    pub fn width(mut self, width: f64) -> Self {
        self.width = width;
        self
    }
    /// Set straight RGBA8.
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
    /// Set the line's end-cap shape without exposing a second style object.
    pub fn cap(mut self, cap: LineCap) -> Self {
        self.appearance.cap = cap;
        self
    }
    /// Set how connected segments meet.
    pub fn join(mut self, join: LineJoin) -> Self {
        self.appearance.join = join;
        self
    }
    /// Set the finite miter limit, at least one; checked when the style is applied.
    pub fn miter_limit(mut self, limit: f32) -> Self {
        self.appearance.miter_limit = limit;
        self
    }
    /// Set alternating on/off lengths in logical pixels; validated using the engine's dash model.
    pub fn dashed(mut self, pattern: &[f64]) -> Result<Self, AppError> {
        self.dash = Some(
            matplotlib_gx_core::render::primitives::stroke::LineDash::new(
                pattern,
                0.,
                self.appearance.cap,
                self.appearance.join,
                self.appearance.miter_limit,
            )
            .map_err(AppError::backend)?,
        );
        Ok(self)
    }
    pub(crate) fn resolved_dash(
        self,
    ) -> Result<Option<matplotlib_gx_core::render::primitives::stroke::LineDash>, AppError> {
        self.dash
            .map(|dash| {
                matplotlib_gx_core::render::primitives::stroke::LineDash::new(
                    dash.intervals_points(),
                    dash.offset_points(),
                    self.appearance.cap,
                    self.appearance.join,
                    self.appearance.miter_limit,
                )
                .map_err(AppError::backend)
            })
            .transpose()
    }
}
/// Filled circular scatter, with a fixed diameter in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct ScatterStyle {
    pub(crate) size: f64,
    pub(crate) color: Color,
}
impl Default for ScatterStyle {
    fn default() -> Self {
        Self {
            size: 6.,
            color: Color::BLACK,
        }
    }
}
impl ScatterStyle {
    /// Black circles, six logical pixels in diameter.
    pub fn new() -> Self {
        Self::default()
    }
    /// Set diameter, independent of World zoom.
    pub fn size(mut self, size: f64) -> Self {
        self.size = size;
        self
    }
    /// Set face color.
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }
}
/// A simple polygon's fill color.
#[derive(Clone, Copy, Debug)]
pub struct FillStyle {
    /// Straight RGBA8 fill.
    pub color: Color,
}
impl Default for FillStyle {
    fn default() -> Self {
        Self {
            color: Color::BLACK,
        }
    }
}
/// Single-line text. Position is the left end of the baseline in the chosen space.
#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    /// Font size in logical pixels, independent of World zoom.
    pub size: f64,
    /// Straight RGBA8.
    pub color: Color,
}
impl Default for TextStyle {
    fn default() -> Self {
        Self {
            size: 16.,
            color: Color::BLACK,
        }
    }
}

/// A clip rectangle in top-left logical screen pixels, independent of object Space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipRect {
    pub(crate) min: [f64; 2],
    pub(crate) max: [f64; 2],
}
impl ClipRect {
    /// Construct from opposite corners; reversed edges are normalized and empty clips are legal.
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Self, AppError> {
        if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) {
            return Err(AppError::new("clip edges must be finite"));
        }
        Ok(Self {
            min: [x0.min(x1), y0.min(y1)],
            max: [x0.max(x1), y0.max(y1)],
        })
    }
    pub(crate) fn physical(
        self,
        height: u32,
        scale: f64,
    ) -> Result<matplotlib_gx_core::draw::clip::ClipRect, AppError> {
        matplotlib_gx_core::draw::clip::ClipRect::from_display_pixels(
            self.min[0] * scale,
            f64::from(height) - self.max[1] * scale,
            self.max[0] * scale,
            f64::from(height) - self.min[1] * scale,
        )
        .map_err(AppError::backend)
    }
}

pub use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineJoin};
/// Half-open image update rectangle, measured in texels.
#[derive(Clone, Copy, Debug)]
pub struct PixelRect {
    /// First column.
    pub x: u32,
    /// First row.
    pub y: u32,
    /// Number of columns.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
}

#[derive(Clone, Copy)]
pub(crate) struct View {
    pub center: [f64; 2],
    pub height: f64,
}
impl View {
    pub fn validate(self) -> Result<Self, AppError> {
        if self.center.iter().all(|v| v.is_finite()) && self.height.is_finite() && self.height > 0.
        {
            Ok(self)
        } else {
            Err(AppError::new(
                "view requires finite center and positive finite height",
            ))
        }
    }
    pub fn world(self, p: [f64; 2], logical: [f64; 2]) -> [f64; 2] {
        let units = self.height / logical[1];
        [
            self.center[0] + (p[0] - logical[0] * 0.5) * units,
            self.center[1] - (p[1] - logical[1] * 0.5) * units,
        ]
    }
}
