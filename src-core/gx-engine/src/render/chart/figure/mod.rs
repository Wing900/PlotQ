//! Typed painter-ordered Figure descriptions; no GPU resources or submission.
#[cfg(feature = "gpu-marker")]
mod markers;
mod prepare;
#[cfg(feature = "gpu-marker")]
pub use markers::{FigureMarker, FigureMarkers};
#[cfg(feature = "gpu-image")]
mod images;
#[cfg(feature = "gpu-image")]
pub use images::{FigureImage, FigureImages};

#[cfg(feature = "gpu-fill")]
mod fills;
#[cfg(feature = "gpu-fill")]
pub use fills::{FigureFill, FigureFills};

/// Optional borrowed native authorities; existing FigureFrame literals stay valid.
#[derive(Default)]
pub struct FigureResources<'a> {
    /// Borrowed retained curve paths in the same global painter order as strokes.
    pub paths: &'a [crate::render::primitives::stroke::CurveRenderRequest<'a>],
    /// Resident marker collections, when that feature is enabled.
    #[cfg(feature = "gpu-marker")]
    pub markers: Option<FigureMarkers<'a>>,
    /// Resident image payloads, when that feature is enabled.
    #[cfg(feature = "gpu-image")]
    pub images: Option<FigureImages<'a>>,
    /// Resident polygon meshes, when enabled.
    #[cfg(feature = "gpu-fill")]
    pub fills: Option<FigureFills<'a>>,
    #[doc(hidden)]
    pub _lifetime: std::marker::PhantomData<&'a ()>,
}

mod types;
pub(crate) use prepare::PreparedFigure;
#[cfg(feature = "experimental-depth")]
pub use types::Scene3dReceipt;
pub use types::{FigureFrame, FigureFrameReceipt, FigureItem, FigurePrimitive, FigureRect};
