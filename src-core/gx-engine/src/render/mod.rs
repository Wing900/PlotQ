//! Product GPU target management (experimental, wgpu backend).
//!
//! This module is compiled only with the crate feature `gpu`; model, solve and
//! geometry stay device-independent. The line drawing entry is
//! [`line::LineRenderer`]: CPU preparation, resident point buffers and static
//! WGSL expansion. The deleted CPU/lyon stroke mesh pipeline has no
//! compatibility entry.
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

use std::fmt;

/// GPU primitive implementations: preparation and encoding only.
///
/// A primitive never creates a surface, never submits a queue and never reads
/// back pixels. It consumes the core memory/target facilities and encodes into
/// the pass a backend hands it.
pub mod primitives;

/// Polyline stroke primitive (historical `render::line` path).
///
/// The single truth now lives in [`primitives::stroke`]; this module keeps the
/// historical `render::line` import paths compiling during the core/primitives
/// decoupling.
pub mod line {
    pub use crate::render::primitives::stroke::{
        AGG_CURVE_TOLERANCE_PX, CurveCommand, CurveLimits, CurvePreparer, CurveRenderRequest,
        CurveStatus, CurveTolerance, DEFAULT_CURVE_TOLERANCE_PX, DEFAULT_MAX_CURVE_COMMANDS,
        DEFAULT_MAX_CURVE_POINTS, DEFAULT_MAX_SEGMENTS_PER_CURVE, DEFAULT_MAX_SUBDIVISION_DEPTH,
        LineAppearance, LineCapabilities, LineCap, LineComputeStats, LineDash, LineDrawStats,
        LineEncodeStats, LineError, LineFramePlan, LineFrameStats, LineInstancing, LineJoin,
        LinePreparer, LinePrecision, LineRenderRequest, LineRenderer, LineRendererInstance,
        LineResourcePlan, LineSlotKind, LineSupport, LineTargetInfo, LineView,
        MAX_DASH_INTERVALS, MAX_SUBDIVISION_DEPTH, PrepareCurveOutcome, PrepareLimits,
        PrepareOutcome, PreparedCurve, PreparedLine,
    };
    #[cfg(feature = "experimental-depth")]
    pub use crate::render::primitives::stroke::PrepareProbe;
    #[cfg(feature = "experimental-depth")]
    pub(crate) use crate::render::primitives::stroke::{
        DepthStages, slot_draws_instanced,
    };
}

/// Text primitive (historical `render::text` path).
///
/// The single truth now lives in [`primitives::text`]; this module keeps the
/// historical `render::text` import paths compiling during the core/primitives
/// decoupling.
#[cfg(feature = "gpu-text")]
pub mod text {
    pub use crate::render::primitives::text::{
        BufferKey, GlyphonPlacement, TextAreaSpec, TextOverlay, TextRenderError, TextRenderStats,
        TextResources, atlas_color_mode, distinct_buffers, validate_specs,
    };
}

/// Leaf contracts shared by the render routes.
///
/// Target contract, clear/export/text-blend boundaries, the shared arena,
/// the frame upload collector, the resource counters and the completion
/// waits. The modules here depend on no other render module.
pub mod core;

/// Shared GPU storage arena for solid lines.
///
/// The single truth now lives in [`core::memory::arena`]; this module keeps
/// the historical `render::buffer_arena` import paths compiling during the
/// core/primitives decoupling.
pub mod buffer_arena {
    pub use crate::render::core::memory::arena::ArenaStats;
}

/// Frame-scoped resource uploads.
///
/// The single truth now lives in [`core::memory::upload`]; this module keeps
/// the historical `render::upload` import paths compiling during the
/// core/primitives decoupling.
pub mod upload {
    pub use crate::render::core::memory::upload::{UploadSource, UploadTraceEntry};
}

/// Process-wide GPU resource creation counters.
///
/// The single truth now lives in [`core::diagnostics::counters`]; this module
/// keeps the historical `render::counters` import paths compiling during the
/// core/primitives decoupling.
pub mod counters {
    pub use crate::render::core::diagnostics::counters::{ResourceCounters, snapshot};
}

pub use config::{RendererConfig, StorageStrategy};

#[cfg(feature = "experimental-depth")]
pub mod depth;

/// Shared final-colour contract for the depth route's final target.
///
/// Compiles with `experimental-depth`, which owns the storage it describes.
/// The one glyphon-dependent accessor, [`output::TextBlend::color_mode`], is
/// gated on `gpu-text` inside the module, so a build without text still gets
/// the representation, the target and the export boundary.
#[cfg(feature = "experimental-depth")]
pub mod output;

mod config;
mod diagnostics;
/// Render backends: frame assembly and queue submit ownership.
///
/// Offscreen and surface each hold one frame-coordinator role over the
/// shared device and the primitives; see [`backends`] for the boundary
/// rules every backend obeys.
pub mod backends;

#[cfg(feature = "experimental-depth")]
pub use depth::{DepthFrameReport, DepthUnsupported};
pub use diagnostics::{CompletionTiming, DrawCpuStages, GpuTiming, ObservedWait, SplitTiming};
pub use line::{
    CurveLimits, CurveRenderRequest, CurveStatus, CurveTolerance, LineAppearance, LineComputeStats,
    LineDrawStats, LineEncodeStats, LineError, LineFramePlan, LineFrameStats, LineInstancing,
    LineRenderRequest, LineRendererInstance, LineTargetInfo, LineView,
};
pub use backends::readback::ReadbackTiming;
pub use backends::surface::{PresentOutcome, SurfaceRenderer, SurfaceTiming};
pub use upload::{UploadSource, UploadTraceEntry};

/// Target texture format used for the offscreen color target.
pub const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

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
    /// Window surface creation, configuration or acquisition failed.
    Surface(String),
    /// Explicit readback failed to map within the timeout.
    Readback(String),
    /// GPU wait for the readback submission failed or timed out.
    Poll(String),
    /// The ordered MSAA depth route does not support this frame.
    #[cfg(feature = "experimental-depth")]
    DepthUnsupported(depth::DepthUnsupported),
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
                "no hardware DX12 integrated/discrete adapter found; software adapters rejected"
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
            Self::Surface(message) => write!(f, "window surface failed: {message}"),
            Self::Readback(message) => write!(f, "readback failed: {message}"),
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

/// Immutable identity of the actually selected adapter and render configuration.
#[derive(Debug, Clone)]
pub struct RendererInfo {
    /// Adapter name reported by wgpu.
    pub adapter: String,
    /// Backend name (for this task, `Dx12`).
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

/// Reusable offscreen target: one instance, adapter, device, queue, line entry
/// and fixed-size target textures live for the renderer's whole lifetime.
///
/// Line draw requests prepare resources before the pass, then encode into one
/// render pass with a single clear. `readback` is an explicit verification
/// entry point; the line draw path never maps buffers or waits for the GPU.
pub struct OffscreenRenderer {
    info: RendererInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
    line: line::LineRenderer,
    multisampled: Option<wgpu::TextureView>,
    resolved: wgpu::Texture,
    resolved_view: wgpu::TextureView,
    width: u32,
    height: u32,
    background: wgpu::Color,
    #[cfg(feature = "experimental-depth")]
    background_srgb8: [u8; 4],
    readback_staging: Option<wgpu::Buffer>,
    last_draw_submission: Option<wgpu::SubmissionIndex>,
    last_draw_cpu: Option<DrawCpuStages>,
    timestamp_support: bool,
    timestamp_probe: Option<diagnostics::TimestampProbe>,
    last_line_stats: Option<line::LineDrawStats>,
    last_frame_stats: Option<line::LineFrameStats>,
    #[cfg(feature = "experimental-depth")]
    depth: Option<depth::DepthRoute>,
    #[cfg(feature = "experimental-depth")]
    last_depth_report: Option<depth::DepthFrameReport>,
    /// Whether the current attachments hold a depth frame that was encoded but
    /// not yet committed.
    ///
    /// The depth encode step sets it before the text pass runs, and the commit
    /// and abort paths clear it. It is what
    /// [`OffscreenRenderer::encode_text_overlay_into_depth`] gates on, because
    /// `last_depth_report` only exists after the submit.
    #[cfg(feature = "experimental-depth")]
    depth_frame_encoded: bool,
    #[cfg(feature = "experimental-depth")]
    last_prepare_probe: Option<line::PrepareProbe>,
    #[cfg(feature = "gpu-text")]
    text: Option<text::TextResources>,
    #[cfg(feature = "gpu-text")]
    last_text_stats: Option<text::TextRenderStats>,
    #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
    depth_text: Option<text::TextResources>,
}

impl OffscreenRenderer {
    /// Identity of the adapter, format, AA mode and coordinate mapping.
    pub fn info(&self) -> &RendererInfo {
        &self.info
    }

    /// Linear background color reserved for the outer frame clear.
    ///
    /// The line route never clears a target. This accessor keeps the target
    /// property available to the eventual single frame pass.
    pub fn background(&self) -> wgpu::Color {
        self.background
    }

    /// Work reported by the most recent successful line prepare.
    ///
    /// This keeps the historical prepare-only meaning. Use
    /// [`Self::last_frame_stats`] for actual encoded draws, scissor sets and
    /// compute counters.
    pub fn last_line_stats(&self) -> Option<line::LineDrawStats> {
        self.last_line_stats
    }

    /// Observation-only split of the most recent prepare call.
    ///
    /// The fields divide the same call [`Self::last_draw_cpu`] reports as
    /// `pack`, so they add up to it. A frame prepared by a route that does not
    /// stamp the probe reports `None`.
    #[cfg(feature = "experimental-depth")]
    pub fn last_line_probe(&self) -> Option<line::PrepareProbe> {
        self.last_prepare_probe
    }

    /// Prepare, compute and encode counters for the most recent successful
    /// frame.
    pub fn last_frame_stats(&self) -> Option<line::LineFrameStats> {
        self.last_frame_stats
    }

    /// Shared-arena counters, or `None` for a renderer built without the arena.
    pub fn arena_stats(&self) -> Option<buffer_arena::ArenaStats> {
        self.line.arena_stats()
    }

    /// Cumulative index lookups the resident-line store has answered.
    ///
    /// Measurement only. The count covers the renderer's whole lifetime, so a
    /// caller that wants one frame's cost subtracts two readings around it.
    pub fn line_lookups(&self) -> u64 {
        self.line.line_lookups()
    }

    /// Whether solid lines use the shared storage arena.
    pub fn uses_arena(&self) -> bool {
        self.line.uses_arena()
    }

    /// Drop every resident line and start the arena from empty buffers.
    pub fn clear_line_resources_with_arena_reset(&mut self) {
        self.line.clear_with_arena_reset(&self.device);
    }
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
                label: Some("GX multisampled target"),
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
