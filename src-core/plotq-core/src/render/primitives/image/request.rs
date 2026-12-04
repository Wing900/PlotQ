//! Request validation and texel-space geometry.
//!
//! The request layer owns input validity: it rejects an unsupported input with
//! a typed error and never silently corrects a caller's data. Both payload
//! contracts share [`ImageRequest::validate_layout`], so a second entry point
//! cannot drop a check the first one has.

use super::colors::{LUT_MAX_BINS, LUT_MIN_BINS, LutSpec};
use super::error::ImageError;

/// Row/column orientation of the source array, matplotlib `origin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Row 0 of the array is drawn at the top of the extent.
    Upper,
    /// Row 0 of the array is drawn at the bottom of the extent.
    Lower,
}

/// Interpolation mode.
///
/// Nearest is the only mode the product supports. Bilinear is named here so a
/// request for it is a typed reject rather than a silent nearest draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpMode {
    /// Nearest texel, matplotlib `interpolation='nearest'`.
    Nearest,
    /// Bilinear on the scalar field; not supported by the product yet.
    ScalarBilinear,
    /// Bilinear on the mapped RGBA; not supported by the product yet.
    RgbaBilinear,
}

impl InterpMode {
    /// Name used in typed rejects.
    pub fn name(self) -> &'static str {
        match self {
            Self::Nearest => "InterpMode::Nearest",
            Self::ScalarBilinear => "InterpMode::ScalarBilinear",
            Self::RgbaBilinear => "InterpMode::RgbaBilinear",
        }
    }
}

/// Which resident texture path an image uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataPath {
    /// Resident `R32Float` scalar texture, GPU normalize and LUT lookup.
    ScalarGpu,
    /// Caller supplies premultiplied encoded `Rgba8Unorm` bytes directly.
    ///
    /// The pixels are uploaded verbatim; the only arithmetic left is the
    /// scalar alpha, applied once in the shader's direct branch.
    Rgba8User,
}

impl DataPath {
    /// Whether this path consumes caller-supplied RGBA8 bytes.
    pub fn is_rgba8_input(self) -> bool {
        matches!(self, Self::Rgba8User)
    }

    /// Name used in typed rejects.
    pub fn name(self) -> &'static str {
        match self {
            Self::ScalarGpu => "DataPath::ScalarGpu",
            Self::Rgba8User => "DataPath::Rgba8User",
        }
    }

    /// Texel format of the resident data texture.
    pub fn format(self) -> wgpu::TextureFormat {
        match self {
            Self::ScalarGpu => wgpu::TextureFormat::R32Float,
            Self::Rgba8User => wgpu::TextureFormat::Rgba8Unorm,
        }
    }

    /// Bytes per texel of the resident data texture.
    pub fn texel_bytes(self) -> u32 {
        4
    }
}

/// Validated image request: extent, origin, interpolation, norm and LUT.
#[derive(Debug, Clone)]
pub struct ImageRequest {
    /// Array extent `(rows, cols)`; row-major data follows this order.
    pub dims: (u32, u32),
    /// Data-coordinate extent `(left, right, bottom, top)`. A reversed pair is
    /// legal and becomes ordered bounds plus a flip flag.
    pub extent: [f64; 4],
    /// Draw orientation.
    pub origin: Origin,
    /// Interpolation mode.
    pub interp: InterpMode,
    /// Resident texture path.
    pub path: DataPath,
    /// Lower norm bound.
    pub vmin: f64,
    /// Upper norm bound.
    pub vmax: f64,
    /// Matplotlib `clip` flag for out-of-range values.
    pub clip: bool,
    /// Shared discrete LUT (N bins plus under/over/bad), sRGB-encoded u8.
    pub lut: LutSpec,
}

impl ImageRequest {
    /// Validate the request's own invariants, independent of payload and device.
    ///
    /// Both input contracts share this: dims must be non-zero, the LUT must be
    /// in range, the norm must be ordered, and the interpolation must be one
    /// the resident path can honour. Keeping it in one place is what stops a
    /// second entry point from silently dropping a check the first one has.
    pub fn validate_layout(&self) -> Result<(), ImageError> {
        if self.dims.0 == 0 || self.dims.1 == 0 {
            return Err(ImageError::EmptyData);
        }
        if self.interp != InterpMode::Nearest {
            return Err(ImageError::UnsupportedPathInterp {
                path: self.path.name(),
                interp: self.interp.name(),
            });
        }
        let bins = self.lut.bins();
        if !(LUT_MIN_BINS..=LUT_MAX_BINS).contains(&bins) {
            return Err(ImageError::LutSizeOutOfRange { bins });
        }
        if self.lut.packed().len() != (bins as usize + 3) * 4 {
            return Err(ImageError::LutLengthMismatch {
                bins,
                actual: self.lut.packed().len(),
            });
        }
        if !self.vmin.is_finite() || !self.vmax.is_finite() || self.vmin > self.vmax {
            return Err(ImageError::VminAboveVmax {
                vmin: self.vmin,
                vmax: self.vmax,
            });
        }
        if !self.extent.iter().all(|v| v.is_finite()) {
            return Err(ImageError::InvalidExtent("non-finite bound"));
        }
        let [l, r, b, t] = self.extent;
        if l == r || b == t {
            return Err(ImageError::InvalidExtent("zero-width or zero-height"));
        }
        Ok(())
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

    /// Check a scalar payload against the declared dims.
    pub fn validate_scalar(&self, data: &[f32]) -> Result<(), ImageError> {
        self.validate_layout()?;
        if self.path.is_rgba8_input() {
            return Err(ImageError::ScalarInputForRgba8Path);
        }
        let expected = self.texel_count()?;
        if data.len() != expected {
            return Err(ImageError::DataLengthMismatch {
                expected,
                actual: data.len(),
            });
        }
        Ok(())
    }

    /// Check a caller-supplied RGBA8 payload against the declared dims.
    ///
    /// The caller owns the mapping, so the only invariant added here is that
    /// the buffer is exactly one `Rgba8Unorm` texel per declared dim. The
    /// shared layout checks still run first, so a zero-sized request is
    /// rejected before any upload.
    pub fn validate_rgba8(&self, pixels: &[u8]) -> Result<(), ImageError> {
        self.validate_layout()?;
        if !self.path.is_rgba8_input() {
            return Err(ImageError::Rgba8InputForScalarPath);
        }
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

/// An unsigned integer rectangle in texel space: inclusive origin, exclusive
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
    /// The whole image.
    pub fn full(rows: u32, cols: u32) -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: cols,
            y1: rows,
        }
    }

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
    use crate::render::primitives::image::colors::tests::ramp_lut;

    fn req() -> ImageRequest {
        ImageRequest {
            dims: (4, 8),
            extent: [-0.5, 7.5, -0.5, 3.5],
            origin: Origin::Upper,
            interp: InterpMode::Nearest,
            path: DataPath::ScalarGpu,
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
            lut: ramp_lut(8),
        }
    }

    #[test]
    fn rejects_zero_dims_on_both_contracts() {
        let mut r = req();
        r.dims = (0, 8);
        assert_eq!(r.validate_scalar(&[]), Err(ImageError::EmptyData));
        r.path = DataPath::Rgba8User;
        assert_eq!(r.validate_rgba8(&[]), Err(ImageError::EmptyData));
    }

    #[test]
    fn rejects_vmin_above_vmax_and_non_finite() {
        let mut r = req();
        r.vmin = 1.0;
        r.vmax = 0.0;
        assert!(matches!(
            r.validate_layout(),
            Err(ImageError::VminAboveVmax { .. })
        ));
        r.vmin = f64::NAN;
        r.vmax = 1.0;
        assert!(matches!(
            r.validate_layout(),
            Err(ImageError::VminAboveVmax { .. })
        ));
    }

    #[test]
    fn rejects_bilinear_on_both_paths() {
        let mut r = req();
        r.interp = InterpMode::ScalarBilinear;
        assert!(matches!(
            r.validate_layout(),
            Err(ImageError::UnsupportedPathInterp { .. })
        ));
        r.path = DataPath::Rgba8User;
        r.interp = InterpMode::RgbaBilinear;
        assert!(matches!(
            r.validate_layout(),
            Err(ImageError::UnsupportedPathInterp { .. })
        ));
    }

    #[test]
    fn scalar_payload_on_rgba_path_is_a_typed_reject() {
        let mut r = req();
        r.path = DataPath::Rgba8User;
        assert_eq!(
            r.validate_scalar(&[0.0; 32]),
            Err(ImageError::ScalarInputForRgba8Path)
        );
        assert_eq!(
            r.validate_rgba8(&[0; 128]),
            Ok(()),
            "the correct payload is accepted"
        );
    }

    #[test]
    fn rgba8_payload_on_scalar_path_is_a_typed_reject() {
        let r = req();
        assert_eq!(
            r.validate_rgba8(&[0; 128]),
            Err(ImageError::Rgba8InputForScalarPath)
        );
    }

    #[test]
    fn length_contracts_are_exact() {
        let r = req();
        assert_eq!(
            r.validate_scalar(&[0.0; 31]),
            Err(ImageError::DataLengthMismatch {
                expected: 32,
                actual: 31
            })
        );
        let mut rgba = req();
        rgba.path = DataPath::Rgba8User;
        assert_eq!(
            rgba.validate_rgba8(&[0; 127]),
            Err(ImageError::Rgba8LengthMismatch {
                expected: 128,
                actual: 127
            })
        );
    }

    #[test]
    fn oversized_declaration_is_a_typed_reject() {
        let mut r = req();
        r.dims = (u32::MAX, u32::MAX);
        //  fits in a 64-bit usize, so the texel count is exact;
        // the RGBA8 byte count is the product that can overflow, and that is
        // where the guard has to fire.
        assert_eq!(
            r.texel_count().ok(),
            Some((u32::MAX as usize) * (u32::MAX as usize))
        );
        assert!(matches!(
            r.rgba8_byte_len(),
            Err(ImageError::PayloadSizeOverflow { .. })
        ));
    }

    #[test]
    fn reversed_extent_becomes_ordered_bounds_with_flip_flags() {
        let mut r = req();
        r.extent = [7.5, -0.5, 3.5, -0.5];
        let ordered = r.ordered_extent();
        assert_eq!(ordered.left, -0.5);
        assert_eq!(ordered.right, 7.5);
        assert!(ordered.flip_x);
        assert!(ordered.flip_y);
    }

    #[test]
    fn zero_width_extent_is_rejected() {
        let mut r = req();
        r.extent = [1.0, 1.0, 0.0, 1.0];
        assert!(matches!(
            r.validate_layout(),
            Err(ImageError::InvalidExtent(_))
        ));
    }
}
