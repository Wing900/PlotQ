// PlotQ enables one native backend per target in Cargo.toml. Do not let
// unrelated dependencies that enable more wgpu features change that choice.
pub(super) const NATIVE_BACKEND: wgpu::Backends = if cfg!(target_os = "macos") {
    wgpu::Backends::METAL
} else if cfg!(target_os = "windows") {
    wgpu::Backends::DX12
} else if cfg!(target_os = "linux") {
    wgpu::Backends::VULKAN
} else {
    wgpu::Backends::empty()
};

fn native_instance() -> Result<wgpu::Instance, super::RenderError> {
    // Instance::new panics if this build lacks an applicable backend.
    if !wgpu::Instance::enabled_backend_features().intersects(NATIVE_BACKEND) {
        return Err(super::RenderError::DeviceRequest(format!(
            "no native PlotQ GPU backend enabled for {}",
            std::env::consts::OS
        )));
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = NATIVE_BACKEND;
    Ok(wgpu::Instance::new(descriptor))
}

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
