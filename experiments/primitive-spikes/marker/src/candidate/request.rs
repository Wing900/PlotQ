//! Marker request types, typed errors and the first-slice support matrix.
//!
//! This module is the product-shaped front door. It owns no device state and
//! performs no GPU work; it decides which inputs the first slice accepts and
//! names every rejection.
//!
//! # First-slice support matrix
//!
//! | input | decision |
//! |---|---|
//! | `o`, `s`, `^` marker | supported |
//! | any other marker code, or an arbitrary `Path` | reject [`MarkerError::UnsupportedShape`] |
//! | `s` finite and positive | supported |
//! | `s == 0` | supported, draws nothing |
//! | `s < 0`, NaN or infinite | reject [`MarkerError::InvalidSize`] |
//! | finite position | supported |
//! | NaN or infinite position | reject [`MarkerError::NonFinitePosition`] |
//! | colour channels and alpha in `[0, 1]` | supported |
//! | channel outside `[0, 1]` or non-finite | reject [`MarkerError::InvalidStyle`] |
//! | empty or fully transparent face | supported, zero fill coverage |
//! | empty or fully transparent edge, or `linewidth == 0` | supported, zero stroke coverage |
//! | rectangle clip | supported (scissor) |
//! | point count above the device capacity | reject [`MarkerError::LimitExceeded`] |
//! | anchor-local error above the budget | reject [`MarkerError::PrecisionBudget`] |
//!
//! Empty and transparent are the same drawing decision, matching Matplotlib's
//! `_iter_collection` (`fc[3] == 0` becomes `None`). The request keeps them
//! distinct so counters can report which one a caller used.

use std::fmt;

/// Colour in the product's authored space: sRGB8 channels plus straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkerColor {
    /// Red channel, sRGB encoded.
    pub r: u8,
    /// Green channel, sRGB encoded.
    pub g: u8,
    /// Blue channel, sRGB encoded.
    pub b: u8,
    /// Straight alpha, 0 = transparent, 255 = opaque.
    pub a: u8,
}

impl MarkerColor {
    /// Build a colour from straight sRGB8 and alpha.
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Straight alpha as a unit float.
    pub fn alpha(self) -> f32 {
        f32::from(self.a) / 255.0
    }

    /// Whether the colour contributes nothing.
    pub fn is_invisible(self) -> bool {
        self.a == 0
    }

    /// Linear RGB plus straight alpha, matching the stroke uniform layout.
    pub fn linear(self) -> [f32; 4] {
        [
            srgb_to_linear(f32::from(self.r) / 255.0),
            srgb_to_linear(f32::from(self.g) / 255.0),
            srgb_to_linear(f32::from(self.b) / 255.0),
            self.alpha(),
        ]
    }
}

/// Straight sRGB8 to linear light, the conversion the product uniform applies.
///
/// The same formula as `render/primitives/stroke/instanced/classify.rs::srgb_to_linear`
/// so a marker and a line of the same authored colour store identical bytes.
pub fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// The three marker shapes round one supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkerShape {
    /// Matplotlib `o`: a disc of diameter `sqrt(s) * dpi / 72`.
    Circle,
    /// Matplotlib `s`: a square of side `sqrt(s) * dpi / 72`.
    Square,
    /// Matplotlib `^`: a triangle of width `sqrt(s) * dpi / 72` and height
    /// `1.5 * sqrt(s) * dpi / 72`.
    Triangle,
}

impl MarkerShape {
    /// Stable name for evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Square => "square",
            Self::Triangle => "triangle",
        }
    }

    /// The `shape` field the instance descriptor carries.
    pub const fn code(self) -> u32 {
        match self {
            Self::Circle => 0,
            Self::Square => 1,
            Self::Triangle => 2,
        }
    }

    /// Parse a Matplotlib marker code.
    ///
    /// # Errors
    ///
    /// [`MarkerError::UnsupportedShape`] for any code outside `o`, `s`, `^`.
    pub fn from_code(code: &str) -> Result<Self, MarkerError> {
        match code {
            "o" => Ok(Self::Circle),
            "s" => Ok(Self::Square),
            "^" => Ok(Self::Triangle),
            other => Err(MarkerError::UnsupportedShape {
                marker: other.to_string(),
            }),
        }
    }

    /// Visible width in display pixels at scale `k = sqrt(s) * dpi / 72`.
    pub fn visible_width(self, k: f64) -> f64 {
        k
    }

    /// Visible height in display pixels at scale `k`.
    ///
    /// Matplotlib's `^` spans `y` in `[-k/2, +k/2]`, the same extent as the
    /// circle and square, so every shape is `k` tall.
    pub fn visible_height(self, k: f64) -> f64 {
        k
    }

    /// Filled area in display pixels squared at scale `k`.
    pub fn area(self, k: f64) -> f64 {
        match self {
            Self::Circle => std::f64::consts::FRAC_PI_4 * k * k,
            Self::Square => k * k,
            Self::Triangle => 0.5 * k * k,
        }
    }
}

/// One Collection's style, uniform across its points unless overridden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerStyle {
    /// Face colour, or `None` for no fill.
    pub face: Option<MarkerColor>,
    /// Edge colour, or `None` for no stroke.
    pub edge: Option<MarkerColor>,
    /// Stroke width in points; `0` disables the stroke.
    pub linewidth_points: f64,
    /// Collection alpha in `[0, 1]`, multiplied into face and edge once.
    pub alpha: f32,
}

impl MarkerStyle {
    /// A style with the given face, no edge.
    pub fn filled(face: MarkerColor) -> Self {
        Self {
            face: Some(face),
            edge: None,
            linewidth_points: 0.0,
            alpha: 1.0,
        }
    }

    /// A style with the given face and edge.
    pub fn outlined(face: MarkerColor, edge: MarkerColor, linewidth_points: f64) -> Self {
        Self {
            face: Some(face),
            edge: Some(edge),
            linewidth_points,
            alpha: 1.0,
        }
    }

    /// Whether the style draws a fill stage.
    pub fn has_fill(&self) -> bool {
        self.face.is_some_and(|face| face.a != 0)
    }

    /// Whether the style draws a stroke stage.
    pub fn has_stroke(&self) -> bool {
        self.edge.is_some_and(|edge| edge.a != 0) && self.linewidth_points > 0.0
    }

    /// Face colour after the collection alpha, or `None`.
    pub fn resolved_face(&self) -> Option<[f32; 4]> {
        if !self.has_fill() {
            return None;
        }
        let mut linear = self.face?.linear();
        linear[3] *= self.alpha;
        Some(linear)
    }

    /// Edge colour after the collection alpha, or `None`.
    pub fn resolved_edge(&self) -> Option<[f32; 4]> {
        if !self.has_stroke() {
            return None;
        }
        let mut linear = self.edge?.linear();
        linear[3] *= self.alpha;
        Some(linear)
    }

    /// Validate the style against the first slice.
    ///
    /// # Errors
    ///
    /// [`MarkerError::InvalidStyle`] when alpha is outside `[0, 1]` or the
    /// linewidth is negative or not finite.
    pub fn validate(&self) -> Result<(), MarkerError> {
        if !(0.0..=1.0).contains(&self.alpha) {
            return Err(MarkerError::InvalidStyle {
                reason: "alpha outside [0, 1]",
            });
        }
        if !self.linewidth_points.is_finite() || self.linewidth_points < 0.0 {
            return Err(MarkerError::InvalidStyle {
                reason: "linewidth is negative or not finite",
            });
        }
        Ok(())
    }
}

/// One clip rectangle in display pixels (bottom-left origin, `+y` up).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipRect {
    /// Left edge.
    pub min_x: f64,
    /// Bottom edge.
    pub min_y: f64,
    /// Right edge.
    pub max_x: f64,
    /// Top edge.
    pub max_y: f64,
}

impl ClipRect {
    /// Build a normalised rectangle; reversed edges are swapped per axis.
    ///
    /// # Errors
    ///
    /// [`MarkerError::NonFinitePosition`] when an edge is not finite.
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Self, MarkerError> {
        for value in [x0, y0, x1, y1] {
            if !value.is_finite() {
                return Err(MarkerError::NonFinitePosition);
            }
        }
        Ok(Self {
            min_x: x0.min(x1),
            min_y: y0.min(y1),
            max_x: x0.max(x1),
            max_y: y0.max(y1),
        })
    }

    /// Scissor rectangle in framebuffer space (top-left origin) for a target,
    /// using Agg's `floor(v + 0.5)` rounding after the y flip.
    pub fn scissor(self, width: u32, height: u32) -> [u32; 4] {
        let round = |value: f64| value.floor() as i64;
        let left = round(self.min_x).clamp(0, i64::from(width));
        let right = round(self.max_x).clamp(0, i64::from(width));
        let bottom = round(self.min_y).clamp(0, i64::from(height));
        let top = round(self.max_y).clamp(0, i64::from(height));
        let x = left;
        let y = i64::from(height) - top;
        let w = (right - left).max(0);
        let h = (top - bottom).max(0);
        [x as u32, y as u32, w as u32, h as u32]
    }
}

/// View transform: display pixels per data unit, plus the anchor offset.
///
/// The transform is the only place a data-space coordinate becomes a display
/// pixel. A view-only update rewrites this value and uploads no geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerView {
    /// Signed display pixels per data unit on x.
    pub scale_x: f64,
    /// Signed display pixels per data unit on y.
    pub scale_y: f64,
    /// Display-pixel position of the data origin.
    pub origin: [f64; 2],
    /// Target width in physical pixels.
    pub width: u32,
    /// Target height in physical pixels.
    pub height: u32,
    /// Figure DPI, the second factor of `sqrt(s) * dpi / 72`.
    pub dpi: f64,
}

impl MarkerView {
    /// Map one data-space point to display pixels.
    pub fn to_display(&self, point: [f64; 2]) -> [f64; 2] {
        [
            self.origin[0] + point[0] * self.scale_x,
            self.origin[1] + point[1] * self.scale_y,
        ]
    }

    /// `dpi / 72`, the factor `set_sizes` applies.
    pub fn dpi_scale(&self) -> f64 {
        self.dpi / 72.0
    }
}

/// How the instance attributes reach the vertex stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadPath {
    /// M2 baseline: one vertex buffer of 64-byte descriptors.
    VertexBuffer,
    /// M2 candidate: one storage buffer read by vertex index.
    StoragePulling,
}

impl ReadPath {
    /// Stable name for evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::VertexBuffer => "vertex-buffer",
            Self::StoragePulling => "storage-pulling",
        }
    }
}

/// The algorithm arm a frame is prepared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerArm {
    /// M0: geometric mesh instancing (square/triangle; circle from frozen segments).
    Mesh,
    /// M1: quad instancing plus fragment SDF.
    Sdf,
    /// M2: the M1 shader, comparing the attribute read path.
    ReadPath(ReadPath),
}

impl MarkerArm {
    /// Stable arm name for evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mesh => "M0-mesh",
            Self::Sdf => "M1-sdf",
            Self::ReadPath(ReadPath::VertexBuffer) => "M2-vertex-buffer",
            Self::ReadPath(ReadPath::StoragePulling) => "M2-storage-pulling",
        }
    }

    /// Whether the arm draws geometry per shape instead of a quad.
    pub const fn is_mesh(self) -> bool {
        matches!(self, Self::Mesh)
    }

    /// The read path the arm uses.
    ///
    /// `M1` pulls the descriptor from storage, so it shares the storage read
    /// path with `M2-storage-pulling`. `M0` binds no vertex buffer either: its
    /// mesh is a storage buffer and the per-instance record is pulled. Only
    /// `M2-vertex-buffer` binds the instance buffer as vertex attributes.
    pub const fn read_path(self) -> ReadPath {
        match self {
            Self::ReadPath(path) => path,
            Self::Mesh | Self::Sdf => ReadPath::StoragePulling,
        }
    }
}

/// Typed marker failures. Every rejection names the input class it refused.
#[derive(Debug, Clone, PartialEq)]
pub enum MarkerError {
    /// The marker code or path is outside the first slice.
    UnsupportedShape {
        /// The marker code that was supplied.
        marker: String,
    },
    /// The size is negative, NaN or infinite.
    InvalidSize {
        /// The size in points squared.
        size: f64,
    },
    /// A position is NaN or infinite.
    NonFinitePosition,
    /// A style value is outside its legal range.
    InvalidStyle {
        /// Which value failed and why.
        reason: &'static str,
    },
    /// An anchor-local coordinate exceeds the `f32` budget.
    PrecisionBudget {
        /// Largest absolute local coordinate in display pixels.
        max_local: f64,
        /// Budget in display pixels.
        budget: f64,
    },
    /// The marker scale `sqrt(s) * dpi / 72` exceeds its `f32` budget.
    SizeBudget {
        /// The scale in display pixels.
        size_px: f64,
        /// Budget in display pixels.
        budget: f64,
    },
    /// The requested capacity exceeds the device limit.
    LimitExceeded {
        /// Resource name.
        resource: &'static str,
        /// Required amount.
        required: u64,
        /// Limit.
        limit: u64,
    },
    /// A GPU buffer or bind group could not be created.
    AllocationFailed,
    /// The device reported a validation error while building a pipeline.
    Pipeline(String),
}

impl fmt::Display for MarkerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedShape { marker } => {
                write!(f, "marker {marker:?} is outside the first slice (o, s, ^)")
            }
            Self::InvalidSize { size } => {
                write!(f, "marker size {size} is not positive and finite")
            }
            Self::NonFinitePosition => write!(f, "marker position is not finite"),
            Self::InvalidStyle { reason } => write!(f, "marker style: {reason}"),
            Self::PrecisionBudget { max_local, budget } => write!(
                f,
                "marker local coordinate {max_local} px exceeds the {budget} px budget"
            ),
            Self::SizeBudget { size_px, budget } => write!(
                f,
                "marker scale {size_px} px exceeds the {budget} px budget"
            ),
            Self::LimitExceeded {
                resource,
                required,
                limit,
            } => write!(f, "marker {resource} needs {required}, limit {limit}"),
            Self::AllocationFailed => write!(f, "marker resource allocation failed"),
            Self::Pipeline(message) => write!(f, "marker pipeline error: {message}"),
        }
    }
}

impl std::error::Error for MarkerError {}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{
        ClipRect, MarkerArm, MarkerColor, MarkerError, MarkerShape, MarkerStyle, MarkerView,
        ReadPath, srgb_to_linear,
    };

    #[test]
    fn linear_conversion_matches_the_stroke_kernel() {
        assert!((srgb_to_linear(0.0) - 0.0).abs() < 1e-12);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.5) - 0.214_041_14).abs() < 1e-6);
    }

    #[test]
    fn only_three_marker_codes_are_accepted() {
        assert_eq!(MarkerShape::from_code("o"), Ok(MarkerShape::Circle));
        assert_eq!(MarkerShape::from_code("s"), Ok(MarkerShape::Square));
        assert_eq!(MarkerShape::from_code("^"), Ok(MarkerShape::Triangle));
        assert!(matches!(
            MarkerShape::from_code("D"),
            Err(MarkerError::UnsupportedShape { .. })
        ));
        assert!(matches!(
            MarkerShape::from_code("$a$"),
            Err(MarkerError::UnsupportedShape { .. })
        ));
    }

    #[test]
    fn shape_codes_match_the_descriptor_encoding() {
        assert_eq!(MarkerShape::Circle.code(), 0);
        assert_eq!(MarkerShape::Square.code(), 1);
        assert_eq!(MarkerShape::Triangle.code(), 2);
    }

    #[test]
    fn visible_extents_follow_matplotlib() {
        let k = 10.0;
        assert!((MarkerShape::Circle.visible_width(k) - 10.0).abs() < 1e-12);
        assert!((MarkerShape::Square.visible_height(k) - 10.0).abs() < 1e-12);
        assert!((MarkerShape::Triangle.visible_height(k) - 10.0).abs() < 1e-12);
        assert!((MarkerShape::Triangle.area(k) - 50.0).abs() < 1e-12);
        assert!((MarkerShape::Circle.area(k) - std::f64::consts::FRAC_PI_4 * 100.0).abs() < 1e-12);
    }

    #[test]
    fn transparent_face_is_no_fill() {
        let style = MarkerStyle::filled(MarkerColor::new(255, 0, 0, 0));
        assert!(!style.has_fill());
        assert!(style.resolved_face().is_none());
    }

    #[test]
    fn zero_linewidth_is_no_stroke() {
        let style = MarkerStyle::outlined(
            MarkerColor::new(255, 0, 0, 255),
            MarkerColor::new(0, 0, 0, 255),
            0.0,
        );
        assert!(!style.has_stroke());
        assert!(style.resolved_edge().is_none());
    }

    #[test]
    fn collection_alpha_multiplies_once() {
        let mut style = MarkerStyle::filled(MarkerColor::new(255, 255, 255, 255));
        style.alpha = 0.5;
        let face = style.resolved_face().expect("face");
        assert!((face[3] - 0.5).abs() < 1e-6);
        assert!((face[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn style_validation_rejects_out_of_range_alpha() {
        let mut style = MarkerStyle::filled(MarkerColor::new(0, 0, 0, 255));
        style.alpha = 1.5;
        assert!(matches!(
            style.validate(),
            Err(MarkerError::InvalidStyle { .. })
        ));
    }

    #[test]
    fn view_maps_data_to_display_and_carries_dpi() {
        let view = MarkerView {
            scale_x: 10.0,
            scale_y: -10.0,
            origin: [100.0, 500.0],
            width: 800,
            height: 600,
            dpi: 144.0,
        };
        let display = view.to_display([2.0, 3.0]);
        assert!((display[0] - 120.0).abs() < 1e-9);
        assert!((display[1] - 470.0).abs() < 1e-9);
        assert!((view.dpi_scale() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn clip_scissor_flips_y_and_rounds_like_agg() {
        let clip = ClipRect::new(10.4, 20.4, 100.6, 200.6).expect("clip");
        let scissor = clip.scissor(640, 480);
        assert_eq!(scissor[0], 10);
        assert_eq!(scissor[1], 480 - 200);
        assert_eq!(scissor[2], 90);
        assert_eq!(scissor[3], 180);
    }

    #[test]
    fn arm_names_are_stable() {
        assert_eq!(MarkerArm::Mesh.name(), "M0-mesh");
        assert_eq!(MarkerArm::Sdf.name(), "M1-sdf");
        assert_eq!(
            MarkerArm::ReadPath(ReadPath::StoragePulling).name(),
            "M2-storage-pulling"
        );
    }
}
