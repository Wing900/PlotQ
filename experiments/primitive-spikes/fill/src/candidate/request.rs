//! Fill primitive candidate: request types, typed errors and the support
//! matrix.
//!
//! This module is the product-shaped front door. It owns no device state and
//! performs no GPU work; it decides which inputs the first slice accepts and
//! names every rejection. The support matrix is explicit because a fill
//! algorithm's preconditions differ per input class: a convex polygon, a
//! monotone band and a self-intersecting path cannot share one answer.
//!
//! # First-slice support matrix
//!
//! | input | decision |
//! |---|---|
//! | closed straight-edge polygon, convex or concave | supported |
//! | CW or CCW winding, negative signed area | supported (winding normalised) |
//! | repeated closing point, adjacent duplicate points | supported (dropped) |
//! | zero-area or fewer than three distinct points | typed reject `Degenerate` |
//! | very short edge (below the merge tolerance) | merged, then re-checked |
//! | self-intersecting outline | typed reject `SelfIntersecting` |
//! | holes | typed reject `HolesUnsupported` |
//! | curves | typed reject `CurvedEdgeUnsupported` |
//! | monotone band, no crossing | supported (fixed index template) |
//! | band with a crossing | split at the crossing, or typed reject |
//! | band with NaN / masked sample | split into runs, NaN run dropped |
//! | rectangle clip | supported (scissor, not geometry) |
//!
//! Rejections are values, never silent skips: a caller that ignores a
//! rejection would draw nothing where the input asked for a fill, so the
//! driver treats every rejection as a reported outcome.

use std::fmt;

/// Colour in the product's authored space: sRGB8 channels plus straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FillColor {
    /// Red channel, sRGB encoded.
    pub r: u8,
    /// Green channel, sRGB encoded.
    pub g: u8,
    /// Blue channel, sRGB encoded.
    pub b: u8,
    /// Straight alpha, 0 = transparent, 255 = opaque.
    pub a: u8,
}

impl FillColor {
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
}

/// Straight sRGB8 to linear light, the conversion the product uniform applies.
///
/// The same formula as the stroke instanced classifier
/// (`render/primitives/stroke/instanced/classify.rs::srgb_to_linear`) so a fill
/// and a line of the same authored colour store identical linear bytes.
pub fn srgb_to_linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

impl FillColor {
    /// Linear RGB plus straight alpha, matching the stroke uniform layout.
    pub fn linear(self) -> [f32; 4] {
        [
            srgb_to_linear(f32::from(self.r) / 255.0),
            srgb_to_linear(f32::from(self.g) / 255.0),
            srgb_to_linear(f32::from(self.b) / 255.0),
            self.alpha(),
        ]
    }

    /// Authored sRGB channels as unit floats plus straight alpha.
    ///
    /// The fill fragment stage writes encoded bytes directly, so it needs the
    /// authored value rather than linear light. Keeping both entries here makes
    /// the choice explicit at the call site and lets the shader contract stay
    /// one conversion.
    pub fn encoded(self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            self.alpha(),
        ]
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
    pub fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<Self, FillError> {
        for value in [x0, y0, x1, y1] {
            if !value.is_finite() {
                return Err(FillError::NonFiniteCoordinate);
            }
        }
        Ok(Self {
            min_x: x0.min(x1),
            min_y: y0.min(y1),
            max_x: x0.max(x1),
            max_y: y0.max(y1),
        })
    }
}

/// Axis-aligned rectangle in display pixels, the source of a band.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayRect {
    /// Left edge.
    pub min_x: f64,
    /// Bottom edge.
    pub min_y: f64,
    /// Right edge.
    pub max_x: f64,
    /// Top edge.
    pub max_y: f64,
}

/// View transform: display pixels per data unit, plus the anchor offset.
///
/// The transform is the only place a data-space coordinate becomes a display
/// pixel. A view-only update rewrites this value and uploads no geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillView {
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
}

impl FillView {
    /// Map one data-space point to display pixels.
    pub fn to_display(&self, point: [f64; 2]) -> [f64; 2] {
        [
            self.origin[0] + point[0] * self.scale_x,
            self.origin[1] + point[1] * self.scale_y,
        ]
    }

    /// Map a data-space rectangle to a display rectangle.
    pub fn rect_to_display(&self, rect: &DisplayRect) -> DisplayRect {
        let a = self.to_display([rect.min_x, rect.min_y]);
        let b = self.to_display([rect.max_x, rect.max_y]);
        DisplayRect {
            min_x: a[0].min(b[0]),
            min_y: a[1].min(b[1]),
            max_x: a[0].max(b[0]),
            max_y: a[1].max(b[1]),
        }
    }
}

/// Which tessellator produced a mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tessellator {
    /// `earcut` 0.4.12, a Rust port of mapbox/earcut.
    Earcut,
    /// `lyon_tessellation` 1.0.23 monotone fill.
    Lyon,
    /// The fixed band template: two triangles per run, no triangulation.
    BandTemplate,
}

impl Tessellator {
    /// Stable name for evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Earcut => "earcut",
            Self::Lyon => "lyon",
            Self::BandTemplate => "band-template",
        }
    }
}

/// The algorithm arm a frame is prepared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillArm {
    /// F0: re-tessellate on every data update.
    Retessellate(Tessellator),
    /// F1: keep the index buffer, rewrite vertices only.
    Resident(Tessellator),
}

impl FillArm {
    /// Whether the arm re-runs triangulation on a data update.
    pub const fn retessellates(self) -> bool {
        matches!(self, Self::Retessellate(_))
    }

    /// The tessellator this arm uses.
    pub const fn tessellator(self) -> Tessellator {
        match self {
            Self::Retessellate(t) | Self::Resident(t) => t,
        }
    }

    /// Stable arm name for evidence files.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Retessellate(_) => "F0-retessellate",
            Self::Resident(_) => "F1-resident",
        }
    }
}

/// Typed fill failures. Every rejection names the input class it refused.
#[derive(Debug, Clone, PartialEq)]
pub enum FillError {
    /// Fewer than three distinct points remain after duplicate removal.
    Degenerate {
        /// Distinct point count that remained.
        points: usize,
    },
    /// The outline's absolute signed area is below the area tolerance.
    ZeroArea {
        /// Absolute signed area in display pixels squared.
        area: f64,
    },
    /// The outline crosses itself.
    SelfIntersecting {
        /// Index of the edge where the crossing was found.
        edge: usize,
    },
    /// The request carries hole rings, which the first slice refuses.
    HolesUnsupported {
        /// Number of hole rings supplied.
        holes: usize,
    },
    /// The request carries curve segments, which the first slice refuses.
    CurvedEdgeUnsupported {
        /// Number of curve segments supplied.
        curves: usize,
    },
    /// A coordinate is NaN or infinite.
    NonFiniteCoordinate,
    /// A data-space coordinate is too large for the f32 error budget.
    PrecisionBudget {
        /// Largest absolute local coordinate in display pixels.
        max_local: f64,
        /// Budget in display pixels.
        budget: f64,
    },
    /// The band's lower and upper boundaries cross inside the sampled range.
    BandCrossing {
        /// Sample index of the first crossing.
        sample: usize,
    },
    /// The band's two boundaries do not share a sample count.
    BandLengthMismatch {
        /// Lower boundary sample count.
        lower: usize,
        /// Upper boundary sample count.
        upper: usize,
    },
    /// The band has fewer than two samples.
    BandTooShort {
        /// Sample count supplied.
        samples: usize,
    },
    /// The requested vertex or index count exceeds the device limit.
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
    /// The device reported a validation error while building the pipeline.
    Pipeline(String),
}

impl fmt::Display for FillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Degenerate { points } => {
                write!(f, "fill outline has {points} distinct points")
            }
            Self::ZeroArea { area } => write!(f, "fill outline area {area} is below tolerance"),
            Self::SelfIntersecting { edge } => {
                write!(f, "fill outline self-intersects at edge {edge}")
            }
            Self::HolesUnsupported { holes } => {
                write!(
                    f,
                    "fill holes are outside the first slice ({holes} supplied)"
                )
            }
            Self::CurvedEdgeUnsupported { curves } => {
                write!(
                    f,
                    "fill curved edges are outside the first slice ({curves} supplied)"
                )
            }
            Self::NonFiniteCoordinate => write!(f, "fill coordinate is not finite"),
            Self::PrecisionBudget { max_local, budget } => write!(
                f,
                "fill local coordinate {max_local} px exceeds the {budget} px budget"
            ),
            Self::BandCrossing { sample } => {
                write!(f, "fill band boundaries cross at sample {sample}")
            }
            Self::BandLengthMismatch { lower, upper } => {
                write!(f, "fill band has {lower} lower and {upper} upper samples")
            }
            Self::BandTooShort { samples } => {
                write!(f, "fill band has {samples} samples, two are required")
            }
            Self::LimitExceeded {
                resource,
                required,
                limit,
            } => write!(f, "fill {resource} needs {required}, limit {limit}"),
            Self::AllocationFailed => write!(f, "fill resource allocation failed"),
            Self::Pipeline(message) => write!(f, "fill pipeline error: {message}"),
        }
    }
}

impl std::error::Error for FillError {}

#[cfg(test)]
mod tests {
    use super::{FillColor, FillError, FillView, srgb_to_linear};

    #[test]
    fn linear_conversion_matches_the_stroke_kernel() {
        assert!((srgb_to_linear(0.0) - 0.0).abs() < 1e-12);
        assert!((srgb_to_linear(1.0) - 1.0).abs() < 1e-6);
        assert!((srgb_to_linear(0.5) - 0.214_041_14).abs() < 1e-6);
    }

    #[test]
    fn colour_alpha_is_straight() {
        let colour = FillColor::new(255, 128, 0, 128);
        assert!((colour.alpha() - 128.0 / 255.0).abs() < 1e-6);
        let linear = colour.linear();
        assert!((linear[3] - 128.0 / 255.0).abs() < 1e-6);
        assert!((linear[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn view_maps_data_to_display() {
        let view = FillView {
            scale_x: 10.0,
            scale_y: -10.0,
            origin: [100.0, 500.0],
            width: 800,
            height: 600,
        };
        let display = view.to_display([2.0, 3.0]);
        assert!((display[0] - 120.0).abs() < 1e-9);
        assert!((display[1] - 470.0).abs() < 1e-9);
    }

    #[test]
    fn rejection_messages_name_the_input_class() {
        let message = FillError::HolesUnsupported { holes: 2 }.to_string();
        assert!(message.contains("holes"));
        let message = FillError::SelfIntersecting { edge: 5 }.to_string();
        assert!(message.contains("self-intersects"));
    }
}
