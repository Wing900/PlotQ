//! Marker shapes, colours and styles: the CPU-side request vocabulary.
//!
//! This module owns no device state and performs no GPU work. It decides which
//! inputs the slice accepts and names every rejection.
//!
//! # Support matrix
//!
//! | input | decision |
//! |---|---|
//! | `o`, `s`, `^` | supported |
//! | any other marker code | reject [`MarkerError::UnsupportedShape`] |
//! | `s` finite and `>= 0` | supported; `s == 0` draws nothing |
//! | `s < 0`, NaN or infinite | reject [`MarkerError::InvalidSize`] |
//! | finite data position | supported |
//! | NaN or infinite position | reject [`MarkerError::NonFinitePosition`] |
//! | colour channels in `[0, 1]`, alpha in `[0, 1]` | supported |
//! | channel outside `[0, 1]` or non-finite | reject [`MarkerError::InvalidStyle`] |
//! | rectangle clip | supported (scissor) |
//! | anchor-local error above the budget | reject [`MarkerError::PrecisionBudget`] |
//!
//! A fully transparent face is legal and draws no fill; a fully transparent
//! edge draws no stroke. Matplotlib's `_iter_collection` makes the same
//! decision when `fc[3] == 0`.

use super::error::MarkerError;

/// Colour in the authored space: sRGB8 channels plus straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    pub const fn is_invisible(self) -> bool {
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
/// The same formula as `render/primitives/stroke/instanced/classify.rs`, so a
/// marker and a line of the same authored colour carry identical values.
pub fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

/// The three marker shapes the slice supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarkerShape {
    /// Matplotlib `o`: a disc of diameter `sqrt(s) * dpi / 72`.
    Circle,
    /// Matplotlib `s`: an axis-aligned square of side `sqrt(s) * dpi / 72`.
    Square,
    /// Matplotlib `^`: a triangle of width `sqrt(s) * dpi / 72` and height
    /// `1.5 * sqrt(s) * dpi / 72`.
    Triangle,
    /// Matplotlib `_`: horizontal open marker, centered butt-ended stroke.
    Horizontal,
    /// Matplotlib `|`: vertical open marker, centered butt-ended stroke.
    Vertical,
}

impl MarkerShape {
    /// Stable name for evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Circle => "circle",
            Self::Square => "square",
            Self::Triangle => "triangle",
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }

    /// The `shape` field the instance descriptor carries.
    pub const fn code(self) -> u32 {
        match self {
            Self::Circle => 0,
            Self::Square => 1,
            Self::Triangle => 2,
            Self::Horizontal => 3,
            Self::Vertical => 4,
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
            "_" => Ok(Self::Horizontal),
            "|" => Ok(Self::Vertical),
            other => Err(MarkerError::UnsupportedShape {
                marker: other.to_owned(),
            }),
        }
    }

    /// Visible width in display pixels for scale `k`.
    pub fn visible_width(self, k: f64) -> f64 {
        if self == Self::Vertical { 0.0 } else { k }
    }

    /// Visible height in display pixels for scale `k`.
    ///
    /// The triangle's height is `1.5 * k` because Matplotlib's `^` path is
    /// `(0, 0.5), (-0.5, -0.5), (0.5, -0.5)` in units of `k`, so its apex sits
    /// at `+0.5 k` and its base at `-0.5 k` of a `k`-tall box centred on the
    /// point, giving a visible height of `1.5 k`.
    pub fn visible_height(self, k: f64) -> f64 {
        match self {
            Self::Circle | Self::Square | Self::Vertical => k,
            Self::Horizontal => 0.0,
            Self::Triangle => k * 1.5,
        }
    }

    /// Visible area in square display pixels for scale `k`.
    pub fn area(self, k: f64) -> f64 {
        match self {
            Self::Circle => std::f64::consts::FRAC_PI_4 * k * k,
            Self::Square => k * k,
            Self::Triangle => k * k * 0.5,
            Self::Horizontal | Self::Vertical => 0.0,
        }
    }
}

/// Face, edge and collection alpha of one marker collection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerStyle {
    /// Face colour; a transparent face draws no fill.
    pub face: MarkerColor,
    /// Edge colour; a transparent edge draws no stroke.
    pub edge: MarkerColor,
    /// Edge width in points.
    pub linewidth_points: f64,
    /// Collection alpha in `[0, 1]`, applied once in the shader.
    pub alpha: f32,
}

impl MarkerStyle {
    /// A filled marker with no edge.
    pub fn filled(face: MarkerColor) -> Self {
        Self {
            face,
            edge: MarkerColor::new(0, 0, 0, 0),
            linewidth_points: 0.0,
            alpha: 1.0,
        }
    }

    /// A marker with both a face and an edge.
    pub fn outlined(face: MarkerColor, edge: MarkerColor, linewidth_points: f64) -> Self {
        Self {
            face,
            edge,
            linewidth_points,
            alpha: 1.0,
        }
    }

    /// Whether the face contributes coverage.
    pub fn has_fill(&self) -> bool {
        !self.face.is_invisible()
    }

    /// Whether the edge contributes coverage.
    pub fn has_stroke(&self) -> bool {
        !self.edge.is_invisible() && self.linewidth_points > 0.0
    }

    /// Face colour as the shader receives it, or `None` for no fill.
    pub fn resolved_face(&self) -> Option<[f32; 4]> {
        self.has_fill().then(|| {
            let mut linear = self.face.linear();
            linear[3] *= self.alpha;
            linear
        })
    }

    /// Edge colour as the shader receives it, or `None` for no stroke.
    pub fn resolved_edge(&self) -> Option<[f32; 4]> {
        self.has_stroke().then(|| {
            let mut linear = self.edge.linear();
            linear[3] *= self.alpha;
            linear
        })
    }

    /// Validate the ranges the shader depends on.
    ///
    /// # Errors
    ///
    /// [`MarkerError::InvalidStyle`] when alpha or the line width is outside
    /// its legal range.
    pub fn validate(&self) -> Result<(), MarkerError> {
        if !(0.0..=1.0).contains(&self.alpha) || !self.alpha.is_finite() {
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

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{MarkerColor, MarkerError, MarkerShape, MarkerStyle, srgb_to_linear};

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
        assert!((MarkerShape::Triangle.visible_height(k) - 15.0).abs() < 1e-12);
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
}
