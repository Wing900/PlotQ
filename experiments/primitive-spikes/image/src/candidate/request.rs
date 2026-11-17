//! Image spike candidate: request validation and typed rejects.
//!
//! Mirrors the product discipline: the request layer owns input validity and
//! rejects unsupported inputs with explicit errors; it never silently
//! corrects a caller's data.

use super::colors::LutSpec;

/// Row/column semantic orientation of the source array, matplotlib `origin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Row 0 of the array is drawn at the top of the extent.
    Upper,
    /// Row 0 of the array is drawn at the bottom of the extent.
    Lower,
}

/// Interpolation mode, frozen as three distinct baselines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpMode {
    /// Nearest texel, no interpolation (matplotlib `interpolation='nearest'`).
    Nearest,
    /// Bilinear on the scalar field, then the discrete LUT lookup
    /// (matplotlib `interpolation_stage='data'` with bilinear).
    ScalarBilinearPreCmap,
    /// Colormap first, then bilinear on the premultiplied RGBA output
    /// (matplotlib `interpolation_stage='rgba'` with bilinear).
    RgbaBilinearPostCmap,
}

/// Which resident texture path the arm uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataPath {
    /// CPU normalize + colormap into a resident `Rgba8Unorm` texture.
    Rgba8Cpu,
    /// Resident `R32Float` scalar texture, GPU normalize + LUT lookup.
    ScalarGpu,
    /// Caller supplies premultiplied encoded `Rgba8Unorm` bytes directly.
    ///
    /// Distinct from [`DataPath::Rgba8Cpu`]: that path takes scalar data and
    /// maps it through norm + LUT here. This path takes RGBA bytes the
    /// caller already produced, so no norm and no LUT apply; the pixels are
    /// uploaded verbatim and the only arithmetic left is the scalar alpha,
    /// applied exactly once in the shader's DIRECT branch.
    Rgba8User,
}

impl DataPath {
    /// Whether this path consumes caller-supplied RGBA8 bytes.
    pub fn is_rgba8_input(self) -> bool {
        matches!(self, Self::Rgba8User)
    }
}

/// Error surfaced by request validation; typed rejects, no silent fixes.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageError {
    /// Empty or zero-sized array.
    EmptyData,
    /// Data length does not match the declared dimensions.
    DataLengthMismatch { expected: usize, actual: usize },
    /// Unsupported element width; lists the supported dtypes for this path.
    UnsupportedDtype(String),
    /// `vmin > vmax`, which matplotlib raises for Normalize too.
    VminAboveVmax { vmin: f64, vmax: f64 },
    /// Texture dimension above the device limit reported at prepare time.
    DimensionLimit { width: u32, height: u32, max: u32 },
    /// LUT bin count outside the frozen experiment range.
    LutSizeOutOfRange { bins: u32 },
    /// Caller-supplied RGBA8 bytes do not fill `rows * cols * 4`.
    Rgba8LengthMismatch { expected: usize, actual: usize },
    /// A scalar payload was handed to a path that wants RGBA8 bytes.
    ///
    /// Rejecting this explicitly keeps "scalar mapped to RGBA" and "user
    /// supplied RGBA8" as separate contracts; silently normalizing the
    /// former into the latter would hide a caller mistake.
    ScalarInputForRgba8Path,
    /// An interpolation mode that this resident path cannot honour.
    ///
    /// Both RGBA-resident paths store final colours and are drawn by the
    /// DIRECT branch, which is a nearest pick. Asking for bilinear on them
    /// would silently render nearest, so the combination is rejected instead.
    /// A product build must not inherit that silent downgrade.
    UnsupportedPathInterp {
        path: &'static str,
        interp: &'static str,
    },
    /// `rows * cols` (or its RGBA8 byte count) does not fit in `usize`.
    ///
    /// Computing the expected length with wrapping arithmetic would make a
    /// huge declared size compare equal to a small buffer and pass the length
    /// check. The multiplication is checked instead.
    PayloadSizeOverflow { rows: u32, cols: u32 },
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyData => write!(f, "image data must be non-empty"),
            Self::DataLengthMismatch { expected, actual } => {
                write!(
                    f,
                    "data length {actual} does not match dims ({expected} texels)"
                )
            }
            Self::UnsupportedDtype(msg) => write!(f, "unsupported dtype: {msg}"),
            Self::VminAboveVmax { vmin, vmax } => {
                write!(f, "vmin {vmin} must be <= vmax {vmax}")
            }
            Self::DimensionLimit { width, height, max } => {
                write!(f, "{width}x{height} exceeds max texture dimension {max}")
            }
            Self::LutSizeOutOfRange { bins } => {
                write!(f, "lut bins {bins} outside [2, 4096]")
            }
            Self::Rgba8LengthMismatch { expected, actual } => {
                write!(
                    f,
                    "rgba8 payload has {actual} bytes, expected {expected} (rows * cols * 4)"
                )
            }
            Self::ScalarInputForRgba8Path => write!(
                f,
                "this path takes premultiplied RGBA8 bytes, not scalar data"
            ),
            Self::UnsupportedPathInterp { path, interp } => {
                write!(f, "{path} cannot honour {interp}; it renders nearest")
            }
            Self::PayloadSizeOverflow { rows, cols } => {
                write!(f, "{rows}x{cols} texels does not fit in a buffer length")
            }
        }
    }
}

impl std::error::Error for ImageError {}

/// Validated image request: extent, origin, interpolation, norm and LUT.
#[derive(Debug, Clone)]
pub struct ImageRequest {
    /// Array extent `(rows, cols)`; row-major data follows this order.
    pub dims: (u32, u32),
    /// Data-coordinate extent `(left, right, bottom, top)`. Values may produce
    /// a reversed axis; the preparer normalizes to ordered bounds plus flip
    /// flags without changing semantics.
    pub extent: [f64; 4],
    /// Draw orientation.
    pub origin: Origin,
    /// Frozen interpolation baseline for this image.
    pub interp: InterpMode,
    /// Resident texture path.
    pub path: DataPath,
    /// Lower norm bound; `None` means autoscale from data at prepare time.
    pub vmin: Option<f64>,
    /// Upper norm bound; `None` means autoscale from data at prepare time.
    pub vmax: Option<f64>,
    /// Matplotlib `clip` flag for out-of-range values.
    pub clip: bool,
    /// Scalar alpha applied to the whole image, in `[0, 1]`.
    pub alpha: f32,
    /// Shared discrete LUT (N bins plus under/over/bad), sRGB-encoded u8.
    pub lut: LutSpec,
}

impl ImageRequest {
    /// Validate the request's own invariants, independent of payload and
    /// device.
    ///
    /// Both input contracts share this: dims must be non-zero, the LUT must be
    /// in range, the norm must be ordered and alpha must be a legal factor.
    /// Keeping it in one place is what stops a second entry point from
    /// silently dropping a check the first one has, which is exactly how the
    /// RGBA8 path came to accept `dims = (0, 0)` and reach texture creation.
    pub fn validate_layout(&self) -> Result<(), ImageError> {
        if self.dims.0 == 0 || self.dims.1 == 0 {
            return Err(ImageError::EmptyData);
        }
        // Both RGBA-resident paths draw through the DIRECT branch, which
        // picks one texel. Accepting a bilinear request on them would render
        // nearest and report success, so the combination is a typed reject.
        if self.path != DataPath::ScalarGpu && self.interp != InterpMode::Nearest {
            return Err(ImageError::UnsupportedPathInterp {
                path: match self.path {
                    DataPath::Rgba8Cpu => "DataPath::Rgba8Cpu",
                    DataPath::Rgba8User => "DataPath::Rgba8User",
                    DataPath::ScalarGpu => "DataPath::ScalarGpu",
                },
                interp: match self.interp {
                    InterpMode::Nearest => "InterpMode::Nearest",
                    InterpMode::ScalarBilinearPreCmap => "InterpMode::ScalarBilinearPreCmap",
                    InterpMode::RgbaBilinearPostCmap => "InterpMode::RgbaBilinearPostCmap",
                },
            });
        }
        if !self.lut.is_valid() {
            return Err(ImageError::LutSizeOutOfRange {
                bins: self.lut.bins(),
            });
        }
        if let (Some(vmin), Some(vmax)) = (self.vmin, self.vmax)
            && vmin > vmax
        {
            return Err(ImageError::VminAboveVmax { vmin, vmax });
        }
        if !(0.0..=1.0).contains(&self.alpha) {
            return Err(ImageError::UnsupportedDtype(format!(
                "alpha {} outside [0,1]",
                self.alpha
            )));
        }
        Ok(())
    }

    /// Validate a scalar request.
    ///
    /// Data length must be checked against the actual payload by the caller;
    /// dimension limits are checked by the preparer, which knows the device.
    pub fn validate(&self) -> Result<(), ImageError> {
        self.validate_layout()
    }

    /// Texel count, rejecting a declaration too large to index.
    pub fn texel_count(&self) -> Result<usize, ImageError> {
        (self.dims.0 as usize)
            .checked_mul(self.dims.1 as usize)
            .ok_or(ImageError::PayloadSizeOverflow {
                rows: self.dims.0,
                cols: self.dims.1,
            })
    }

    /// Expected RGBA8 payload length, checked for overflow.
    ///
    /// Wrapping here would let `rows * cols * 4` alias a small number, so a
    /// buffer of the wrong size could satisfy the equality test.
    pub fn rgba8_byte_len(&self) -> Result<usize, ImageError> {
        self.texel_count()?
            .checked_mul(4)
            .ok_or(ImageError::PayloadSizeOverflow {
                rows: self.dims.0,
                cols: self.dims.1,
            })
    }

    /// Check a caller-supplied RGBA8 payload against the declared dims.
    ///
    /// This is the `Rgba8User` contract: the caller owns the mapping, so the
    /// only invariant added here is that the buffer is exactly one
    /// `Rgba8Unorm` texel per declared dim. The shared layout checks still
    /// run first, so a zero-sized request is rejected before any upload.
    pub fn validate_rgba8(&self, pixels: &[u8]) -> Result<(), ImageError> {
        self.validate_layout()?;
        let expected = self.rgba8_byte_len()?;
        if pixels.len() != expected {
            return Err(ImageError::Rgba8LengthMismatch {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(())
    }

    /// Ordered extent plus flip flags derived from the raw extent.
    ///
    /// Reversed extents are legal: they become ordered bounds with a flip
    /// flag, matching matplotlib's display of reversed-axis extents.
    pub fn ordered_extent(&self) -> OrderedExtent {
        let [l, r, b, t] = self.extent;
        OrderedExtent {
            left: l.min(r),
            right: l.max(r),
            bottom: b.min(t),
            top: b.max(t),
            flip_x: r < l,
            flip_y: t < b,
        }
    }
}

/// Extent normalized to ordered bounds with per-axis reversal flags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderedExtent {
    /// Smallest x bound.
    pub left: f64,
    /// Largest x bound.
    pub right: f64,
    /// Smallest y bound.
    pub bottom: f64,
    /// Largest y bound.
    pub top: f64,
    /// The raw extent's right edge was left of its left edge.
    pub flip_x: bool,
    /// The raw extent's top edge was below its bottom edge.
    pub flip_y: bool,
}

/// An unsigned integer rectangle in texel space, inclusive origin exclusive
/// max, clamped to the image dims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TexelRect {
    /// First column (inclusive).
    pub x0: u32,
    /// First row (inclusive).
    pub y0: u32,
    /// One past the last column.
    pub x1: u32,
    /// One past the last row.
    pub y1: u32,
}

impl TexelRect {
    /// Width in texels.
    pub fn width(&self) -> u32 {
        self.x1.saturating_sub(self.x0)
    }
    /// Height in texels.
    pub fn height(&self) -> u32 {
        self.y1.saturating_sub(self.y0)
    }
    /// Whether the rect selects no texel.
    pub fn is_empty(&self) -> bool {
        self.width() == 0 || self.height() == 0
    }
    /// Intersect with the full image bounds.
    pub fn clamp_to(&mut self, rows: u32, cols: u32) {
        self.x0 = self.x0.min(cols);
        self.y0 = self.y0.min(rows);
        self.x1 = self.x1.min(cols).max(self.x0);
        self.y1 = self.y1.min(rows).max(self.y0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::colors::tests_lut;

    fn req(vmin: f64, vmax: f64) -> ImageRequest {
        ImageRequest {
            dims: (4, 8),
            extent: [-0.5, 7.5, -0.5, 3.5],
            origin: Origin::Upper,
            interp: InterpMode::Nearest,
            path: DataPath::ScalarGpu,
            vmin: Some(vmin),
            vmax: Some(vmax),
            clip: false,
            alpha: 1.0,
            lut: tests_lut(8),
        }
    }

    #[test]
    fn rejects_vmin_above_vmax() {
        assert_eq!(
            req(1.0, 0.0).validate(),
            Err(ImageError::VminAboveVmax {
                vmin: 1.0,
                vmax: 0.0
            })
        );
    }

    #[test]
    fn vmin_equal_vmax_is_legal() {
        assert_eq!(req(0.5, 0.5).validate(), Ok(()));
    }

    #[test]
    fn rejects_empty_dims() {
        let mut r = req(0.0, 1.0);
        r.dims = (0, 8);
        assert_eq!(r.validate(), Err(ImageError::EmptyData));
    }

    /// A zero-sized request must be rejected on the RGBA8 path too.
    ///
    /// The previous `validate_rgba8` only checked norm, alpha and length, so
    /// `dims = (0, 0)` with `pixels = []` satisfied every test it ran and
    /// proceeded to texture creation.
    #[test]
    fn rgba8_path_rejects_zero_dims() {
        let mut r = req(0.0, 1.0);
        r.path = DataPath::Rgba8User;
        r.dims = (0, 0);
        assert_eq!(r.validate_rgba8(&[]), Err(ImageError::EmptyData));
        r.dims = (0, 8);
        assert_eq!(r.validate_rgba8(&[]), Err(ImageError::EmptyData));
        r.dims = (4, 0);
        assert_eq!(r.validate_rgba8(&[]), Err(ImageError::EmptyData));
    }

    /// The shared layout checks apply to both contracts: a bad norm or alpha
    /// cannot slip through the RGBA8 entry point because that entry point
    /// happens to have its own length rule.
    #[test]
    fn both_contracts_share_layout_checks() {
        let mut r = req(1.0, 0.0);
        assert_eq!(
            r.validate(),
            Err(ImageError::VminAboveVmax {
                vmin: 1.0,
                vmax: 0.0
            })
        );
        r.path = DataPath::Rgba8User;
        assert_eq!(
            r.validate_rgba8(&[0_u8; 4 * 8 * 4]),
            Err(ImageError::VminAboveVmax {
                vmin: 1.0,
                vmax: 0.0
            })
        );
    }

    /// A declared size whose byte count cannot be represented must be a
    /// typed reject, never a wrapped length that matches a small buffer.
    #[test]
    fn oversized_declaration_is_a_typed_reject() {
        let mut r = req(0.0, 1.0);
        r.path = DataPath::Rgba8User;
        r.dims = (u32::MAX, u32::MAX);
        assert!(matches!(
            r.validate_rgba8(&[]),
            Err(ImageError::PayloadSizeOverflow { .. })
        ));
    }

    /// The RGBA8 input contract is length-exact: a short or long buffer is a
    /// caller bug, never something to pad or truncate.
    #[test]
    fn rgba8_payload_must_fill_the_declared_dims() {
        let mut r = req(0.0, 1.0);
        r.path = DataPath::Rgba8User;
        assert_eq!(r.validate_rgba8(&[0_u8; 4 * 8 * 4]), Ok(()));
        assert_eq!(
            r.validate_rgba8(&[0_u8; 4 * 8 * 4 - 1]),
            Err(ImageError::Rgba8LengthMismatch {
                expected: 4 * 8 * 4,
                actual: 4 * 8 * 4 - 1
            })
        );
        assert_eq!(
            r.validate_rgba8(&[0_u8; 4 * 8 * 4 + 4]),
            Err(ImageError::Rgba8LengthMismatch {
                expected: 4 * 8 * 4,
                actual: 4 * 8 * 4 + 4
            })
        );
    }

    #[test]
    fn rejects_alpha_outside_unit() {
        let mut r = req(0.0, 1.0);
        r.alpha = 1.5;
        assert!(matches!(r.validate(), Err(ImageError::UnsupportedDtype(_))));
    }

    #[test]
    fn ordered_extent_flags_reversal() {
        let mut r = req(0.0, 1.0);
        r.extent = [7.5, -0.5, 3.5, -0.5];
        let e = r.ordered_extent();
        assert_eq!((e.left, e.right, e.bottom, e.top), (-0.5, 7.5, -0.5, 3.5));
        assert!(e.flip_x && e.flip_y);
        let e2 = req(0.0, 1.0).ordered_extent();
        assert!(!e2.flip_x && !e2.flip_y);
    }

    #[test]
    fn texel_rect_clamps() {
        let mut r = TexelRect {
            x0: 6,
            y0: 2,
            x1: 9,
            y1: 7,
        };
        r.clamp_to(4, 8);
        assert_eq!(
            r,
            TexelRect {
                x0: 6,
                y0: 2,
                x1: 8,
                y1: 4
            }
        );
    }
}
