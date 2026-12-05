#[cfg(all(feature = "experimental-depth", feature = "text"))]
mod figure_surface;
pub(crate) mod offscreen;
pub(crate) mod readback;
pub(crate) mod surface;
#[cfg(all(feature = "experimental-depth", feature = "text"))]
pub use figure_surface::FigureSurface;
/// Unified Figure transaction and native view participants.
#[cfg(feature = "text")]
pub mod composition;
#[cfg(all(feature = "experimental-depth", feature = "text"))]
pub mod scene3d;
pub(crate) mod upload_recovery;

pub use surface::{
    OrderedSurfaceTiming, PresentOutcome, SurfaceAcquire, SurfaceRenderer, SurfaceTiming,
};
/// Mixed-primitive frame contract and submission preparation.
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
pub mod scene;

#[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
mod ordered_text;
#[cfg(all(feature = "gpu", feature = "text"))]
mod resident_overlay;
