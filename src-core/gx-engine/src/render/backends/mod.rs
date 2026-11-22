pub(crate) mod offscreen;
pub(crate) mod readback;
pub(crate) mod surface;
pub(crate) mod upload_recovery;

pub use surface::{
    OrderedSurfaceTiming, PresentOutcome, SurfaceAcquire, SurfaceRenderer, SurfaceTiming,
};
/// Mixed-primitive frame contract and submission preparation.
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
pub mod scene;

#[cfg(all(feature = "gpu", feature = "text"))]
mod resident_overlay;
#[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
mod ordered_text;
