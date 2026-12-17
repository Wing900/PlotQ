//! Offscreen frame coordinator identity and state.
//!
//! [`OffscreenRenderer`] holds the adapter, device, queue, the stroke
//! primitive and fixed-size target textures for the renderer's whole
//! lifetime. Line draw requests prepare resources before the pass, then
//! encode into one render pass with a single clear. `readback` is an explicit
//! verification entry point; the line draw path never maps buffers or waits
//! for the GPU. The frame entries live in `draw`, `depth`, `text` and
//! `diagnostics`; this module owns only the type and its read accessors.

use crate::render::backends::offscreen::diagnostics::TimestampProbe;
use crate::render::core::memory::arena::ArenaStats;
use crate::render::primitives::stroke::{LineDrawStats, LineFrameStats, LineRenderer};
use crate::render::{DrawCpuStages, RendererInfo};

#[cfg(feature = "experimental-depth")]
use crate::render::backends::offscreen::depth::{DepthFrameReport, DepthRoute};
#[cfg(feature = "experimental-depth")]
use crate::render::primitives::stroke::PrepareProbe;
#[cfg(feature = "gpu-text")]
use crate::render::primitives::text::{TextRenderStats, TextResources};

/// Reusable offscreen target: one instance, adapter, device, queue, line entry
/// and fixed-size target textures live for the renderer's whole lifetime.
pub struct OffscreenRenderer {
    pub(crate) runtime_id: std::sync::Arc<()>,
    #[cfg(feature = "text")]
    pub(crate) retained: Option<crate::render::backends::composition::retained::Retained>,
    #[cfg(feature = "text")]
    pub(crate) backdrop: Option<crate::render::backends::composition::backdrop::Backdrop>,
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) instance: wgpu::Instance,
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) adapter: wgpu::Adapter,
    #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
    pub(crate) scene: Option<crate::render::backends::scene::SceneResources>,
    pub(crate) info: RendererInfo,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) line: LineRenderer,
    #[cfg(all(feature = "gpu", feature = "text"))]
    pub(crate) figure_rect: Option<crate::render::primitives::rect::RectRenderer>,
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) figure_alpha:
        Option<crate::render::backends::composition::figure_alpha::FigureAlpha>,
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) composition_depth: Option<wgpu::TextureView>,
    #[cfg(all(feature = "experimental-depth", feature = "text"))]
    pub(crate) scene3d_pipelines:
        std::cell::OnceCell<crate::render::backends::scene3d::ScenePipelines>,
    #[cfg(all(
        feature = "experimental-depth",
        feature = "text",
        feature = "test-hooks"
    ))]
    pub(crate) composition_failure:
        Option<crate::render::backends::composition::CompositionFailure>,
    #[cfg(all(feature = "gpu-marker", feature = "text"))]
    pub(crate) figure_marker: Option<crate::render::primitives::marker::MarkerRenderer>,
    #[cfg(all(feature = "gpu-image", feature = "text"))]
    pub(crate) figure_image: Option<crate::render::primitives::image::ImageRenderer>,
    #[cfg(all(feature = "gpu-fill", feature = "text"))]
    pub(crate) figure_fill: Option<crate::render::primitives::fill::FillRenderer>,
    pub(super) line3d: super::line3d::Line3dState,
    pub(super) axes3d: Option<super::axes3d::ResidentAxes>,
    pub(super) mesh3d: super::scene3d::MeshState,
    pub(super) scatter3d: super::scatter3d::ScatterState,
    pub(crate) multisampled: Option<wgpu::TextureView>,
    pub(crate) resolved: wgpu::Texture,
    pub(crate) resolved_view: wgpu::TextureView,
    pub(crate) width: u32,
    pub(crate) readback_needs_frame: bool,
    pub(crate) height: u32,
    pub(crate) background: wgpu::Color,
    pub(crate) background_srgb8: [u8; 4],
    pub(crate) readback_staging: Option<wgpu::Buffer>,
    pub(crate) last_draw_submission: Option<wgpu::SubmissionIndex>,
    pub(crate) last_draw_cpu: Option<DrawCpuStages>,
    pub(crate) timestamp_support: bool,
    pub(crate) timestamp_probe: Option<TimestampProbe>,
    pub(crate) last_line_stats: Option<LineDrawStats>,
    pub(crate) last_frame_stats: Option<LineFrameStats>,
    #[cfg(feature = "experimental-depth")]
    pub(crate) depth: Option<DepthRoute>,
    #[cfg(feature = "experimental-depth")]
    pub(crate) last_depth_report: Option<DepthFrameReport>,
    /// Whether the current attachments hold a depth frame that was encoded but
    /// not yet committed.
    ///
    /// The depth encode step sets it before the text pass runs, and the commit
    /// and abort paths clear it. It is what
    /// [`OffscreenRenderer::encode_text_overlay_into_depth`] gates on, because
    /// `last_depth_report` only exists after the submit.
    #[cfg(feature = "experimental-depth")]
    pub(crate) depth_frame_encoded: bool,
    #[cfg(feature = "experimental-depth")]
    pub(crate) last_prepare_probe: Option<PrepareProbe>,
    #[cfg(feature = "gpu-text")]
    pub(crate) text: Option<TextResources>,
    #[cfg(feature = "gpu-text")]
    pub(crate) last_text_stats: Option<TextRenderStats>,
    #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
    pub(crate) depth_text: Option<TextResources>,
    #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
    pub(crate) depth_resident_text: Option<crate::render::primitives::text::resident::ResidentText>,
    /// The resident (non-glyphon) text overlay, when this renderer owns one.
    ///
    /// Created by `init_resident_text`, reused for every frame. The backend holds
    /// it so a caller never has to build an overlay or close its lifecycle.
    #[cfg(all(feature = "gpu", feature = "text"))]
    pub(crate) resident_text: Option<crate::render::primitives::text::resident::ResidentText>,
}

impl OffscreenRenderer {
    /// Change the clear color without replacing device-owned Figure resources.
    pub fn set_background(&mut self, background_srgb8: [u8; 4]) {
        self.background_srgb8 = background_srgb8;
        self.background = crate::render::core::target::encoded_clear(background_srgb8);
    }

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
    pub fn last_line_stats(&self) -> Option<LineDrawStats> {
        self.last_line_stats
    }

    /// Observation-only split of the most recent prepare call.
    ///
    /// The fields divide the same call [`Self::last_draw_cpu`] reports as
    /// `pack`, so they add up to it. A frame prepared by a route that does not
    /// stamp the probe reports `None`.
    #[cfg(feature = "experimental-depth")]
    pub fn last_line_probe(&self) -> Option<PrepareProbe> {
        self.last_prepare_probe
    }

    /// Prepare, compute and encode counters for the most recent successful
    /// frame.
    pub fn last_frame_stats(&self) -> Option<LineFrameStats> {
        self.last_frame_stats
    }

    /// Shared-arena counters, or `None` for a renderer built without the arena.
    pub fn arena_stats(&self) -> Option<ArenaStats> {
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
        #[cfg(feature = "text")]
        {
            self.retained = None;
        }
        self.line.clear_with_arena_reset(&self.device);
    }
}
