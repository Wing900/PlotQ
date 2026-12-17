//! Product GPU target management (experimental, wgpu backend).
//!
//! This module is compiled only with the crate feature `gpu`; model, solve and
//! geometry stay device-independent. The line drawing entry is
//! [`primitives::stroke::LineRenderer`]: CPU preparation, resident point
//! buffers and static WGSL expansion. The deleted CPU/lyon stroke mesh
//! pipeline has no compatibility entry.
//!
//! Coordinate mapping is explicit: line points use bottom-left display pixels
//! in `[0, width] x [0, height]`. The shader maps them to NDC with
//! `x_ndc = 2 * x / width - 1` and `y_ndc = 2 * y / height - 1` (viewport =
//! full target; NDC +y is up). The texture/framebuffer row 0 is the top row, so
//! readback rows are written to PNG in buffer order.
//!
//! Antialiasing is an explicit request. When the adapter cannot provide the
//! requested sample count, creation fails with
//! [`RenderError::UnsupportedAntialiasing`]; quality never changes silently.
//! Readback is a separate explicit call and is never performed by a draw.
//!
//! This file is a thin facade: module declarations, stable re-exports and the
//! renderer-level shared types. The frame coordinators live in
//! [`backends::offscreen`] and [`backends::surface`]; the ordered depth route
//! is [`backends::offscreen::depth`]; offscreen timing probes are
//! [`backends::offscreen::diagnostics`].

use std::fmt;

/// GPU primitive implementations: preparation and encoding only.
///
/// A primitive never creates a surface, never submits a queue and never reads
/// back pixels. It consumes the core memory/target facilities and encodes into
/// the pass a backend hands it.
pub mod primitives;

/// Experimental resident 3D projection, prior to stroke integration.
pub mod projection3d;

/// Device-independent assembly from solved chart products to primitive
/// requests. It owns no target, encoder or queue submission.
#[cfg(feature = "text")]
pub mod chart;

/// Leaf contracts shared by the render routes.
///
/// Target contract, clear/export/text-blend boundaries, the shared arena,
/// the frame upload collector, the resource counters and the completion
/// waits. The modules here depend on no other render module.
pub mod core;

pub use config::{RendererConfig, StorageStrategy};
pub use core::diagnostics::transfer3d::Transfer3dStats;

mod config;

/// Render backends: frame assembly and queue submit ownership.
///
/// Offscreen and surface each hold one frame-coordinator role over the
/// shared device and the primitives; see [`backends`] for the boundary
/// rules every backend obeys.
pub mod backends;
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
pub use backends::scene::{SceneCpuStages, SceneFrame, SceneItem, SceneReport};

#[cfg(feature = "experimental-depth")]
pub use backends::offscreen::depth::{
    DEPTH_COLOR_FORMAT, DEPTH_COLOR_REPRESENTATION, DepthFrameReport, DepthUnsupported,
};
pub use backends::offscreen::{
    Axis3dLabel, GpuRuntime, Line3dFrameReceipt, OffscreenRenderer, Scatter3dBlend,
    Scatter3dFrameReceipt, Scene3dFrameReceipt,
};
pub use backends::offscreen::{
    CompletionTiming, DrawCpuStages, GpuTiming, ObservedWait, SplitTiming,
};
pub use backends::readback::{FrameReadback, PendingReadback, ReadbackProfile, ReadbackTiming};
pub use backends::surface::{
    OrderedSurfaceTiming, PresentOutcome, SurfaceAcquire, SurfaceRenderer, SurfaceTiming,
};
pub use primitives::mesh3d::Mesh3dVertex;
pub use primitives::scatter3d::Scatter3dPoint;
pub use primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveStatus, CurveTolerance, LineAppearance, LineComputeStats,
    LineDrawStats, LineEncodeStats, LineError, LineFramePlan, LineFrameStats, LineInstancing,
    LineRenderRequest, LineRendererInstance, LineTargetInfo, LineView,
};

/// Target texture format used for the offscreen color target.
pub const TARGET_FORMAT: wgpu::TextureFormat = core::target::COLOR_FORMAT;

/// Requested antialiasing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Antialiasing {
    /// No multisampling (sample count 1).
    None,
    /// Four samples per pixel, resolved by the GPU into the readback target.
    Msaa4,
}

impl Antialiasing {
    /// Sample count implied by the request.
    pub fn sample_count(self) -> u32 {
        match self {
            Self::None => 1,
            Self::Msaa4 => 4,
        }
    }
}

/// Renderer errors. Every failure is explicit; no silent quality fallback exists.
#[derive(Debug)]
pub enum RenderError {
    /// Width or height is zero.
    InvalidSize,
    /// A color has non-opaque alpha; the first version supports opaque only.
    UnsupportedTransparency,
    /// No hardware integrated or discrete adapter was found.
    NoHardwareAdapter,
    /// Device creation failed.
    DeviceRequest(String),
    /// The adapter cannot provide the requested multisample count and resolve.
    UnsupportedAntialiasing {
        /// Requested sample count.
        requested: u32,
        /// Adapter format capability summary.
        supported: String,
    },
    /// The GPU line route rejected the request or failed validation.
    Line(LineError),
    /// Figure descriptor, text transaction or ordered-frame encoding failed.
    Figure(String),
    /// A bounded resource is still owned by earlier GPU submissions; no frame
    /// was prepared or submitted. The caller may retry after completion.
    FrameBusy,
    /// Resident 3D line setup or frame validation failed.
    Line3d(String),
    /// Experimental scatter setup or frame validation failed.
    Scatter3d(String),
    /// Resident mesh or native 3D frame validation failed.
    Mesh3d(String),
    /// Fill geometry, precision or resource validation failed.
    #[cfg(feature = "gpu-fill")]
    Fill(primitives::fill::FillError),
    /// Image input, precision or resource validation failed.
    #[cfg(feature = "gpu-image")]
    Image(primitives::image::ImageError),
    /// Marker input, precision or resource validation failed.
    #[cfg(feature = "gpu-marker")]
    Marker(primitives::marker::MarkerError),
    /// The mixed scene rejected its own painter order or primitive set.
    #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
    Scene(String),
    /// Window surface creation, configuration or acquisition failed.
    Surface(String),
    /// Explicit readback failed to map within the timeout.
    Readback(String),
    /// Text preparation, validation or encoding failed.
    #[cfg(feature = "gpu-text")]
    Text(primitives::text::TextRenderError),
    /// GPU wait for the readback submission failed or timed out.
    Poll(String),
    /// The ordered MSAA depth route does not support this frame.
    #[cfg(feature = "experimental-depth")]
    DepthUnsupported(backends::offscreen::depth::DepthUnsupported),
    /// A depth readback was requested before any depth frame was submitted.
    #[cfg(feature = "experimental-depth")]
    NoDepthFrame,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSize => write!(f, "render target width and height must be positive"),
            Self::UnsupportedTransparency => {
                write!(f, "this initial renderer supports only alpha = 255")
            }
            Self::NoHardwareAdapter => write!(
                f,
                "no integrated or discrete GPU found for {:?}; software adapters rejected",
                backends::NATIVE_BACKEND
            ),
            Self::DeviceRequest(message) => write!(f, "device request failed: {message}"),
            Self::UnsupportedAntialiasing {
                requested,
                supported,
            } => write!(
                f,
                "requested {requested}x MSAA is unsupported by this format: {supported}"
            ),
            Self::Line(error) => write!(f, "GPU line: {error}"),
            Self::Figure(message) => write!(f, "GPU Figure: {message}"),
            Self::FrameBusy => write!(
                f,
                "GPU Figure busy: resident text submissions are still in flight"
            ),
            Self::Line3d(message) => write!(f, "GPU 3D line: {message}"),
            Self::Mesh3d(message) => write!(f, "GPU 3D mesh: {message}"),
            Self::Scatter3d(message) => write!(f, "GPU 3D scatter: {message}"),
            #[cfg(feature = "gpu-fill")]
            Self::Fill(error) => write!(f, "GPU {error}"),
            #[cfg(feature = "gpu-image")]
            Self::Image(error) => write!(f, "GPU {error}"),
            #[cfg(feature = "gpu-marker")]
            Self::Marker(error) => write!(f, "GPU {error}"),
            #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
            Self::Scene(message) => write!(f, "mixed scene: {message}"),
            Self::Surface(message) => write!(f, "window surface failed: {message}"),
            Self::Readback(message) => write!(f, "readback failed: {message}"),
            #[cfg(feature = "gpu-text")]
            Self::Text(error) => write!(f, "GPU text: {error}"),
            Self::Poll(message) => write!(f, "GPU wait failed: {message}"),
            #[cfg(feature = "experimental-depth")]
            Self::DepthUnsupported(error) => write!(f, "depth route unsupported: {error}"),
            #[cfg(feature = "experimental-depth")]
            Self::NoDepthFrame => write!(
                f,
                "no depth frame was submitted for the current attachments"
            ),
        }
    }
}

impl std::error::Error for RenderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Line(error) => Some(error),
            #[cfg(feature = "gpu-fill")]
            Self::Fill(error) => Some(error),
            #[cfg(feature = "gpu-image")]
            Self::Image(error) => Some(error),
            #[cfg(feature = "gpu-marker")]
            Self::Marker(error) => Some(error),
            #[cfg(feature = "gpu-text")]
            Self::Text(error) => Some(error),
            #[cfg(feature = "experimental-depth")]
            Self::DepthUnsupported(error) => Some(error),
            _ => None,
        }
    }
}

impl From<LineError> for RenderError {
    fn from(error: LineError) -> Self {
        Self::Line(error)
    }
}
#[cfg(feature = "gpu-fill")]
impl From<primitives::fill::FillError> for RenderError {
    fn from(error: primitives::fill::FillError) -> Self {
        Self::Fill(error)
    }
}
#[cfg(feature = "gpu-image")]
impl From<primitives::image::ImageError> for RenderError {
    fn from(error: primitives::image::ImageError) -> Self {
        Self::Image(error)
    }
}
#[cfg(feature = "gpu-marker")]
impl From<primitives::marker::MarkerError> for RenderError {
    fn from(error: primitives::marker::MarkerError) -> Self {
        Self::Marker(error)
    }
}

#[cfg(feature = "gpu-text")]
impl From<primitives::text::TextRenderError> for RenderError {
    fn from(error: primitives::text::TextRenderError) -> Self {
        Self::Text(error)
    }
}

/// Immutable identity of the actually selected adapter and render configuration.
#[derive(Debug, Clone)]
pub struct RendererInfo {
    /// Adapter name reported by wgpu.
    pub adapter: String,
    /// Backend name, e.g. `Metal` or `Dx12`.
    pub backend: String,
    /// Device type; software adapters are rejected before this point.
    pub device_type: String,
    /// Driver description.
    pub driver: String,
    /// Driver information string.
    pub driver_info: String,
    /// Color target format.
    pub format: String,
    /// Actual sample count.
    pub sample_count: u32,
    /// Actual antialiasing label.
    pub antialiasing: String,
    /// Documented display-pixel to NDC mapping.
    pub mapping: String,
}

/// Tightly packed RGBA8 readback of one rendered frame.
#[derive(Debug)]
pub struct RenderImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Straight (non-premultiplied) RGBA8 bytes, row 0 = top row.
    pub rgba: Vec<u8>,
}

/// Convert one opaque sRGB8 color to linear channels for a wgpu clear value.
pub(crate) fn srgb8_to_linear(value: [u8; 4]) -> wgpu::Color {
    let channel = |byte: u8| {
        let normalized = f64::from(byte) / 255.0;
        if normalized <= 0.040_45 {
            normalized / 12.92
        } else {
            ((normalized + 0.055) / 1.055).powf(2.4)
        }
    };
    wgpu::Color {
        r: channel(value[0]),
        g: channel(value[1]),
        b: channel(value[2]),
        a: channel(value[3]),
    }
}

/// Allocate a multisample attachment view, or `None` for a single sample.
pub(crate) fn multisample_view(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    samples: u32,
) -> Option<wgpu::TextureView> {
    (samples > 1).then(|| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("PlotQ multisampled target"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    })
}
