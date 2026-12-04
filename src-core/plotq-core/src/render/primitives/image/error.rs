//! Explicit image input, resource and upload failures.
//!
//! Every rejection is a typed value: an unsupported combination is refused,
//! never rendered as something else. A caller that asks for bilinear on a path
//! that can only pick one texel gets an error, not a nearest image that
//! reports success.

use super::colors::LUT_MAX_BINS;

/// Failure before or during image preparation or encoding.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageError {
    /// A declared dimension is zero.
    EmptyData,
    /// Scalar payload length does not match the declared dimensions.
    DataLengthMismatch {
        /// Texels the declaration implies.
        expected: usize,
        /// Texels supplied.
        actual: usize,
    },
    /// Caller-supplied RGBA8 bytes do not fill `rows * cols * 4`.
    Rgba8LengthMismatch {
        /// Bytes the declaration implies.
        expected: usize,
        /// Bytes supplied.
        actual: usize,
    },
    /// A scalar payload was handed to a path that takes RGBA8 bytes.
    ScalarInputForRgba8Path,
    /// RGBA8 bytes were handed to a path that takes scalar data.
    Rgba8InputForScalarPath,
    /// `rows * cols` (or its RGBA8 byte count) does not fit in `usize`.
    PayloadSizeOverflow {
        /// Declared rows.
        rows: u32,
        /// Declared columns.
        cols: u32,
    },
    /// `vmin > vmax`, which matplotlib's `Normalize` also rejects.
    VminAboveVmax {
        /// Lower bound.
        vmin: f64,
        /// Upper bound.
        vmax: f64,
    },
    /// Scalar alpha outside `[0, 1]`, or not finite.
    AlphaOutOfRange {
        /// Supplied alpha.
        alpha: f32,
    },
    /// LUT bin count outside the supported range.
    LutSizeOutOfRange {
        /// Supplied bin count.
        bins: u32,
    },
    /// The LUT payload length does not equal `(bins + 3) * 4`.
    LutLengthMismatch {
        /// Bin count the payload claims.
        bins: u32,
        /// Bytes supplied.
        actual: usize,
    },
    /// A non-finite or reversed extent, or a quad that is not a rectangle.
    InvalidExtent(&'static str),
    /// An interpolation mode this resident path cannot honour.
    UnsupportedPathInterp {
        /// Resident path name.
        path: &'static str,
        /// Requested interpolation name.
        interp: &'static str,
    },
    /// The declared image exceeds the device's 2D texture dimension limit.
    DimensionLimit {
        /// Width in texels.
        width: u32,
        /// Height in texels.
        height: u32,
        /// Device limit.
        max: u32,
    },
    /// The same image handle appears more than once in one frame.
    ///
    /// Per-draw parameters live in one uniform per image, so a second draw of
    /// the same handle in the same frame would overwrite the first draw's
    /// parameters. The frame is rejected instead.
    DuplicateHandle,
    /// A removed, foreign or recycled handle was supplied.
    StaleHandle,
    /// A frame region would exceed the per-frame texture upload budget.
    UploadBudget {
        /// Bytes the frame would stage.
        bytes: u64,
        /// Budget.
        limit: u64,
    },
    /// Shader or pipeline creation failed validation.
    Pipeline(String),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyData => write!(f, "image dimensions must be non-zero"),
            Self::DataLengthMismatch { expected, actual } => write!(
                f,
                "scalar payload has {actual} values, expected {expected} (rows * cols)"
            ),
            Self::Rgba8LengthMismatch { expected, actual } => write!(
                f,
                "rgba8 payload has {actual} bytes, expected {expected} (rows * cols * 4)"
            ),
            Self::ScalarInputForRgba8Path => write!(
                f,
                "this handle takes premultiplied RGBA8 bytes, not scalar data"
            ),
            Self::Rgba8InputForScalarPath => {
                write!(f, "this handle takes scalar data, not RGBA8 bytes")
            }
            Self::PayloadSizeOverflow { rows, cols } => {
                write!(f, "{cols}x{rows} texels does not fit in a buffer length")
            }
            Self::VminAboveVmax { vmin, vmax } => {
                write!(f, "vmin {vmin} must be <= vmax {vmax}")
            }
            Self::AlphaOutOfRange { alpha } => {
                write!(f, "alpha {alpha} outside [0, 1]")
            }
            Self::LutSizeOutOfRange { bins } => {
                write!(f, "lut bins {bins} outside [2, {LUT_MAX_BINS}]")
            }
            Self::LutLengthMismatch { bins, actual } => write!(
                f,
                "lut payload has {actual} bytes, expected {} for {bins} bins",
                (*bins as usize + 3) * 4
            ),
            Self::InvalidExtent(reason) => write!(f, "invalid image extent: {reason}"),
            Self::UnsupportedPathInterp { path, interp } => {
                write!(f, "{path} cannot honour {interp}")
            }
            Self::DimensionLimit { width, height, max } => {
                write!(f, "{width}x{height} exceeds max texture dimension {max}")
            }
            Self::DuplicateHandle => {
                write!(f, "the same image handle appears twice in one frame")
            }
            Self::StaleHandle => write!(f, "image handle is stale or foreign"),
            Self::UploadBudget { bytes, limit } => {
                write!(
                    f,
                    "image upload of {bytes} bytes exceeds the {limit}-byte budget"
                )
            }
            Self::Pipeline(message) => write!(f, "image pipeline: {message}"),
        }
    }
}

impl std::error::Error for ImageError {}
