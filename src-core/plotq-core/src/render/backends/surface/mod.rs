#[cfg(feature = "experimental-depth")]
mod depth_route;
#[cfg(feature = "experimental-depth")]
mod diagnostics;
mod scatter3d;
#[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
mod scene;
mod scene3d;
// The ordered window coordinator reports its own skip counter and target size
// for every depth build, with or without text, so the accessors live here
// rather than behind `gpu-text`.
#[cfg(feature = "experimental-depth")]
mod text;
// The resident overlay needs the text primitive module, so it is gated on `gpu`
// AND `text`. A `gpu`-only build must not pull in the text stack.
#[cfg(all(feature = "gpu", feature = "text"))]
mod resident_text;
#[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
mod text_acceptance;

use crate::render::core::clock::{Duration, Instant};

use crate::draw::frame::FrameSlot;
use crate::model::LineId;

use crate::render::{
    DrawCpuStages, RenderError, RendererConfig, multisample_view,
    primitives::stroke::{
        CurveRenderRequest, LineDrawStats, LineFrameStats, LineRenderRequest, LineRenderer,
        LineTargetInfo,
    },
    srgb8_to_linear,
};

/// Outcome of a request to display one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentOutcome {
    /// Drawing was submitted and presentation requested.
    Submitted,
    /// A minimized, occluded or temporarily unavailable surface skipped the frame.
    Skipped,
}

/// Result a host or test can force for the next surface acquisition.
///
/// The window system decides these outcomes in production; a headless test
/// cannot make a real surface report `Lost` on demand. Injecting the outcome
/// keeps the frame's reaction to it assertable without a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceAcquire {
    /// A usable texture was acquired.
    Success,
    /// A usable texture was acquired, and the surface should be reconfigured.
    Suboptimal,
    /// The surface no longer matches the window; reconfigure and skip.
    Outdated,
    /// No texture became available in time.
    Timeout,
    /// The window is not visible.
    Occluded,
    /// The surface was lost and the renderer must be recreated.
    Lost,
    /// The acquisition failed validation.
    Validation,
}

/// What one acquisition attempt produced.
///
/// `Skipped` and `Failed` are terminal for the frame: nothing is encoded,
/// submitted or presented. `Frame` carries the acquired texture.
pub(crate) enum Acquired {
    Frame(wgpu::SurfaceTexture),
    Skipped,
    Failed(RenderError),
}

/// Reaction the frame takes to one acquisition result.
///
/// Every acquisition path in this backend reads the reaction from here, so the
/// injected and the real outcome cannot drift apart.
pub(crate) fn acquire_reaction(outcome: SurfaceAcquire) -> AcquireReaction {
    match outcome {
        SurfaceAcquire::Success => AcquireReaction::Draw { reconfigure: false },
        SurfaceAcquire::Suboptimal => AcquireReaction::Draw { reconfigure: true },
        SurfaceAcquire::Outdated => AcquireReaction::Skip { reconfigure: true },
        SurfaceAcquire::Timeout | SurfaceAcquire::Occluded => {
            AcquireReaction::Skip { reconfigure: false }
        }
        SurfaceAcquire::Lost => AcquireReaction::Fail("surface lost; recreate the window renderer"),
        SurfaceAcquire::Validation => {
            AcquireReaction::Fail("surface acquisition failed validation")
        }
    }
}

/// What a frame does with one acquisition result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AcquireReaction {
    /// Encode and submit, optionally requesting a reconfigure afterwards.
    Draw { reconfigure: bool },
    /// Encode nothing, optionally requesting a reconfigure afterwards.
    Skip { reconfigure: bool },
    /// Abort the frame with a surface error.
    Fail(&'static str),
}

/// CPU phases measured for one surface frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct SurfaceTiming {
    /// Time to acquire the current surface texture.
    pub acquire: Duration,
    /// Line preparation, upload and command encoding.
    pub cpu: DrawCpuStages,
    /// Time spent in `Queue::present`.
    pub present: Duration,
    /// Whole surface draw call.
    pub total: Duration,
    #[cfg(feature = "test-hooks")]
    /// CPU duration of text preparation, upload encoding, and draw encoding.
    /// T3 owns upload staging in its prepare path.
    pub text_phases: [Duration; 3],
}

/// CPU intervals of an ordered window frame; no interval measures GPU execution.
#[derive(Debug, Clone, Copy, Default)]
pub struct OrderedSurfaceTiming {
    /// Surface acquisition, including any queue backpressure observed there.
    pub acquire: Duration,
    /// Stroke planning, packing and upload preparation.
    pub prepare: Duration,
    /// Compute, stroke, text and presentation-bridge command encoding.
    pub encode: Duration,
    /// Ordered text preparation and encoding within `encode` (diagnostics).
    #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
    pub text: Duration,
    /// Upload recovery and queue submission, excluding command encoding.
    pub submit: Duration,
    /// Queue presentation call.
    pub present: Duration,
    /// Whole ordered draw call, excluding the caller's text preparation.
    pub total: Duration,
}

/// GPU-only window presentation. The host owns the window and event loop.
pub struct SurfaceRenderer<'window> {
    #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
    scene: Option<crate::render::backends::scene::SceneResources>,
    present_modes: Vec<wgpu::PresentMode>,
    scatter3d: scatter3d::ScatterState,
    native3d: scene3d::Native3d,
    #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
    depth_text: Option<crate::render::primitives::text::TextResources>,
    #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
    depth_resident_text: Option<crate::render::primitives::text::resident::ResidentText>,
    surface: wgpu::Surface<'window>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    line: LineRenderer,
    multisampled: Option<wgpu::TextureView>,
    samples: u32,
    background: wgpu::Color,
    suspended: bool,
    reconfigure: bool,
    last_line_stats: Option<LineDrawStats>,
    last_frame_stats: Option<LineFrameStats>,
    injected_acquire: Option<SurfaceAcquire>,
    injected_draw: bool,
    skipped_frames: u64,
    #[cfg(feature = "experimental-depth")]
    last_ordered_timing: Option<OrderedSurfaceTiming>,
    #[cfg(feature = "experimental-depth")]
    depth: Option<crate::render::backends::offscreen::depth::DepthRoute>,
    #[cfg(feature = "experimental-depth")]
    present_bridge: Option<crate::render::backends::offscreen::depth::DepthPresent>,
    #[cfg(feature = "experimental-depth")]
    last_depth_report: Option<crate::render::backends::offscreen::depth::DepthFrameReport>,
    #[cfg(feature = "experimental-depth")]
    background_srgb8: [u8; 4],
    /// The resident (non-glyphon) text overlay, when this renderer owns one.
    #[cfg(all(feature = "gpu", feature = "text"))]
    resident_text: Option<crate::render::primitives::text::resident::ResidentText>,
    /// Labels the next ordinary frame draws through the resident overlay.
    ///
    /// A caller sets this once; every later `draw_frame*` call draws them, so a
    /// frame with text does not need a different entry point than a frame
    /// without. An empty vector draws no text and stages no upload.
    #[cfg(all(feature = "gpu", feature = "text"))]
    resident_labels: Vec<crate::render::primitives::text::resident::OverlayLabel>,
    /// Receipt of the most recent resident frame this renderer finished.
    ///
    /// `PresentOutcome` says the frame was presented; it cannot say the frame's
    /// bytes reached the device. A parked upload presents over stale content, so
    /// the receipt is what separates a drawn frame from a dropped one.
    #[cfg(all(feature = "gpu", feature = "text"))]
    last_resident_receipt: Option<crate::render::primitives::text::resident::ResidentFrameReceipt>,
    #[cfg(all(feature = "gpu", feature = "text", feature = "test-hooks"))]
    last_resident_frame_work: Option<(usize, u64)>,
    #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
    text_acceptance: text_acceptance::Hooks,
}

impl<'window> SurfaceRenderer<'window> {
    /// Create the renderer for a host window with a positive initial pixel size.
    ///
    /// The surface target can own the window (for example, through an `Arc`).
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'window>>,
        config: RendererConfig,
    ) -> Result<Self, RenderError> {
        let use_arena = config.storage.uses_arena();
        if config.width == 0 || config.height == 0 {
            return Err(RenderError::InvalidSize);
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance
            .create_surface(target)
            .map_err(|error| RenderError::Surface(error.to_string()))?;
        let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
            .into_iter()
            .find(|adapter| {
                adapter.is_surface_supported(&surface)
                    && matches!(
                        adapter.get_info().device_type,
                        wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
                    )
            })
            .ok_or(RenderError::NoHardwareAdapter)?;
        let mut surface_config = surface
            .get_default_config(&adapter, config.width, config.height)
            .ok_or_else(|| RenderError::Surface("adapter has no window configuration".into()))?;
        let capabilities = surface.get_capabilities(&adapter);
        let samples = config.antialiasing.sample_count();
        let supports_samples = |format| {
            samples == 1
                || adapter.get_texture_format_features(format).flags.contains(
                    wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4
                        | wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
                )
        };
        surface_config.format = [
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Bgra8UnormSrgb,
        ]
        .into_iter()
        .find(|&format| capabilities.formats.contains(&format) && supports_samples(format))
        .ok_or_else(|| {
            RenderError::Surface(format!(
                "no supported sRGB window format for {samples} samples"
            ))
        })?;
        surface_config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        {
            surface_config.usage |= capabilities.usages & wgpu::TextureUsages::COPY_SRC;
        }
        surface_config.view_formats.clear();
        surface_config.present_mode = wgpu::PresentMode::Fifo;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("PlotQ window renderer"),
            ..Default::default()
        }))
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        check_size(&device, config.width, config.height)?;
        let mut line = LineRenderer::new(&device, surface_config.format, samples)?;
        if use_arena {
            line.enable_arena(&device);
        }
        #[cfg(feature = "experimental-depth")]
        line.set_instancing(config.instancing);
        let multisampled = multisample_view(
            &device,
            surface_config.format,
            config.width,
            config.height,
            samples,
        );
        surface.configure(&device, &surface_config);
        Ok(Self {
            #[cfg(any(feature = "gpu-fill", feature = "gpu-image", feature = "gpu-marker"))]
            scene: None,
            present_modes: capabilities.present_modes,
            scatter3d: Default::default(),
            native3d: Default::default(),
            #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
            depth_text: None,
            #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
            depth_resident_text: None,
            surface,
            config: surface_config,
            device,
            queue,
            line,
            multisampled,
            samples,
            background: srgb8_to_linear(config.background_srgb8),
            suspended: false,
            reconfigure: false,
            last_line_stats: None,
            last_frame_stats: None,
            injected_acquire: None,
            injected_draw: false,
            skipped_frames: 0,
            #[cfg(feature = "experimental-depth")]
            last_ordered_timing: None,
            #[cfg(feature = "experimental-depth")]
            depth: None,
            #[cfg(feature = "experimental-depth")]
            present_bridge: None,
            #[cfg(feature = "experimental-depth")]
            last_depth_report: None,
            #[cfg(feature = "experimental-depth")]
            background_srgb8: config.background_srgb8,
            #[cfg(all(feature = "gpu", feature = "text"))]
            resident_text: None,
            #[cfg(all(feature = "gpu", feature = "text"))]
            resident_labels: Vec::new(),
            #[cfg(all(feature = "gpu", feature = "text"))]
            last_resident_receipt: None,
            #[cfg(all(feature = "gpu", feature = "text", feature = "test-hooks"))]
            last_resident_frame_work: None,
            #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
            text_acceptance: Default::default(),
        })
    }

    /// Linear background color reserved for the outer frame clear.
    ///
    /// The line route never clears a target. This accessor keeps the target
    /// property available to the single frame pass created here.
    pub fn background(&self) -> wgpu::Color {
        self.background
    }

    /// Select synchronized FIFO or a supported uncapped presentation mode.
    /// Immediate is preferred when disabling VSync; Mailbox is the fallback.
    /// Returns an error when neither uncapped mode is supported.
    pub fn set_vsync(&mut self, enabled: bool) -> Result<(), RenderError> {
        let mode = if enabled {
            wgpu::PresentMode::Fifo
        } else {
            [wgpu::PresentMode::Immediate, wgpu::PresentMode::Mailbox]
                .into_iter()
                .find(|mode| self.present_modes.contains(mode))
                .ok_or_else(|| RenderError::Surface("no uncapped present mode supported".into()))?
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            if !self.suspended {
                self.surface.configure(&self.device, &self.config);
            }
        }
        Ok(())
    }

    /// Actual configured presentation mode.
    pub fn present_mode(&self) -> wgpu::PresentMode {
        self.config.present_mode
    }

    /// Force the outcome of the next acquisition, or resume the real surface.
    ///
    /// The injection is consumed by the next `draw_*` call. `Timeout`,
    /// `Occluded` and `Outdated` skip the frame with no submission; `Lost` and
    /// `Validation` return [`RenderError::Surface`]. An injected `Success` or
    /// `Suboptimal` also skips, because no real texture backs it, and only
    /// reports the reaction; `None` restores the real surface.
    pub fn set_next_acquire(&mut self, outcome: Option<SurfaceAcquire>) {
        self.injected_acquire = outcome;
    }

    /// The pending injected acquisition outcome, if any.
    pub fn next_acquire(&self) -> Option<SurfaceAcquire> {
        self.injected_acquire
    }

    /// Whether the last frame was skipped because an injected `Success` or
    /// `Suboptimal` had no real texture behind it.
    ///
    /// `PresentOutcome::Skipped` alone cannot separate "the window system
    /// refused the frame" from "the test forced a draw reaction". This flag
    /// reports the injected draw case, and is cleared by the next frame.
    pub fn last_acquire_was_injected(&self) -> bool {
        self.injected_draw
    }

    /// Acquire one frame texture, honouring a pending injection.
    ///
    /// The injection is consumed by the call, so one forced outcome affects
    /// exactly one frame.
    pub(crate) fn acquire(&mut self) -> Acquired {
        self.injected_draw = false;
        if let Some(outcome) = self.injected_acquire.take() {
            // An injected success has no real texture behind it, so the frame
            // reports the reaction only and never fakes a present.
            return match acquire_reaction(outcome) {
                AcquireReaction::Fail(message) => {
                    Acquired::Failed(RenderError::Surface(message.into()))
                }
                AcquireReaction::Skip { reconfigure } => {
                    self.reconfigure |= reconfigure;
                    Acquired::Skipped
                }
                AcquireReaction::Draw { reconfigure } => {
                    self.reconfigure |= reconfigure;
                    self.injected_draw = true;
                    Acquired::Skipped
                }
            };
        }
        let (frame, outcome) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => (Some(frame), SurfaceAcquire::Success),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                (Some(frame), SurfaceAcquire::Suboptimal)
            }
            wgpu::CurrentSurfaceTexture::Outdated => (None, SurfaceAcquire::Outdated),
            wgpu::CurrentSurfaceTexture::Timeout => (None, SurfaceAcquire::Timeout),
            wgpu::CurrentSurfaceTexture::Occluded => (None, SurfaceAcquire::Occluded),
            wgpu::CurrentSurfaceTexture::Lost => (None, SurfaceAcquire::Lost),
            wgpu::CurrentSurfaceTexture::Validation => (None, SurfaceAcquire::Validation),
        };
        match acquire_reaction(outcome) {
            AcquireReaction::Fail(message) => {
                Acquired::Failed(RenderError::Surface(message.into()))
            }
            AcquireReaction::Skip { reconfigure } => {
                self.reconfigure |= reconfigure;
                Acquired::Skipped
            }
            AcquireReaction::Draw { reconfigure } => {
                self.reconfigure |= reconfigure;
                frame.map_or(Acquired::Skipped, Acquired::Frame)
            }
        }
    }

    /// Work reported by the most recent successful line prepare.
    ///
    /// This keeps the historical prepare-only meaning. Use
    /// [`Self::last_frame_stats`] for actual encoded draws, scissor sets and
    /// compute counters.
    pub fn last_line_stats(&self) -> Option<LineDrawStats> {
        self.last_line_stats
    }

    /// Prepare, compute and encode counters for the most recent successful
    /// frame.
    pub fn last_frame_stats(&self) -> Option<LineFrameStats> {
        self.last_frame_stats
    }

    /// Update the physical pixel size. A zero size suspends frame acquisition.
    /// Rebuild the line view using the new size before drawing again.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        if width == 0 || height == 0 {
            self.suspended = true;
            return Ok(());
        }
        check_size(&self.device, width, height)?;
        if !self.suspended
            && !self.reconfigure
            && self.config.width == width
            && self.config.height == height
        {
            return Ok(());
        }
        self.suspended = false;
        if self.config.width != width || self.config.height != height {
            self.multisampled = multisample_view(
                &self.device,
                self.config.format,
                width,
                height,
                self.samples,
            );
            self.config.width = width;
            self.config.height = height;
        }
        self.surface.configure(&self.device, &self.config);
        #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
        if let Some(text) = self.depth_text.as_mut() {
            text.resize(&self.queue, width, height);
        }
        #[cfg(all(feature = "gpu-text", feature = "experimental-depth"))]
        if let Some(text) = self.depth_resident_text.as_mut() {
            text.set_target_size(width, height);
        }
        // The resident overlay keeps its atlas; only the target size it maps PlotQ
        // pixels through changes.
        #[cfg(all(feature = "gpu", feature = "text"))]
        if let Some(overlay) = self.resident_text.as_mut() {
            overlay.set_target_size(width, height);
        }
        self.reconfigure = false;
        self.line.set_target(LineTargetInfo {
            width: self.config.width,
            height: self.config.height,
            sample_count: self.samples,
        })?;
        #[cfg(feature = "experimental-depth")]
        {
            // Attachments and the present bridge follow the window size. The
            // device, depth pipelines and resident line resources survive.
            if let Some(route) = self.depth.as_mut() {
                route.resize(&self.device, self.config.width, self.config.height)?;
                if let Some(bridge) = self.present_bridge.as_mut() {
                    bridge.rebind(&self.device, route.resolved_view());
                }
            }
            self.last_depth_report = None;
        }
        Ok(())
    }

    /// Drop resident GPU buffers for one line.
    pub fn remove_line(&mut self, id: LineId) -> bool {
        self.line.remove_line(id)
    }

    /// Drop all resident line buffers and bind groups.
    pub fn clear_line_resources(&mut self) {
        self.line.clear();
    }

    /// Shared-arena counters, or `None` for a renderer built without the arena.
    pub fn arena_stats(&self) -> Option<crate::render::core::memory::arena::ArenaStats> {
        self.line.arena_stats()
    }

    /// Whether solid lines use the shared storage arena.
    pub fn uses_arena(&self) -> bool {
        self.line.uses_arena()
    }

    /// Drop every resident line and start the arena from empty buffers.
    pub fn clear_line_resources_with_arena_reset(&mut self) {
        self.line.clear_with_arena_reset(&self.device);
    }

    /// Number of lines with resident GPU state.
    pub fn resident_line_count(&self) -> usize {
        self.line.resident_line_count()
    }

    /// Draw one line into the window image and request presentation.
    pub fn draw_line(
        &mut self,
        request: LineRenderRequest<'_>,
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_frame(&[request])
    }

    /// Draw zero or more lines into one window frame and present once.
    ///
    /// All lines share one render pass, one clear and one MSAA resolve. Lines
    /// are encoded after that clear, so earlier lines remain visible.
    pub fn draw_frame(
        &mut self,
        requests: &[LineRenderRequest<'_>],
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_frame_inner(requests, &[], None, false, None)
            .map(|(outcome, _)| outcome)
    }

    /// Draw lines and paths in an explicit unified slot order with per-slot clip.
    ///
    /// One pass, one clear and one resolve are used. `slots` follows the
    /// `draw::frame::FrameSlot` rules; an empty clip skips only that slot.
    pub fn draw_frame_ordered(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[crate::render::primitives::stroke::CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_frame_inner(lines, paths, Some(slots), false, None)
            .map(|(outcome, _)| outcome)
    }

    /// Draw lines, paths and resident text in one window frame.
    ///
    /// This is the ordinary user path with text: the frame still has one
    /// acquire, one clear, one encoder and one submit. `labels` replaces whatever
    /// the previous frame drew, and an empty slice draws no text while staging no
    /// upload. `service` is only borrowed for the frame's rasterisation.
    ///
    /// The resident transaction follows the same lifecycle as the line plan: it
    /// is prepared after acquisition, encoded into the frame's single encoder,
    /// and closed only after the submission is real. A frame the surface skips
    /// never opens it, and a failing encode aborts it instead of publishing.
    ///
    /// Call [`Self::init_resident_text`] before submitting nonempty labels.
    ///
    /// # Errors
    ///
    /// [`RenderError`] for a failed acquisition, a failed line prepare or encode,
    /// or a refused resident frame (illegal turn, stale atlas reference, an atlas
    /// that cannot place a glyph inside its pinned set).
    #[cfg(all(feature = "gpu", feature = "text"))]
    pub fn draw_frame_with_resident_text(
        &mut self,
        requests: &[LineRenderRequest<'_>],
        labels: Vec<crate::render::primitives::text::resident::OverlayLabel>,
        service: &mut crate::text::TextService,
    ) -> Result<PresentOutcome, RenderError> {
        self.resident_labels = labels;
        self.last_resident_receipt = None;
        #[cfg(feature = "test-hooks")]
        {
            self.last_resident_frame_work = None;
        }
        self.draw_frame_inner(requests, &[], None, false, Some(service))
            .map(|(outcome, _)| outcome)
    }

    #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
    #[doc(hidden)]
    pub fn draw_resident_timed_for_acceptance(
        &mut self,
        labels: Vec<crate::render::primitives::text::resident::OverlayLabel>,
        service: &mut crate::text::TextService,
    ) -> Result<(PresentOutcome, SurfaceTiming), RenderError> {
        self.resident_labels = labels;
        self.last_resident_receipt = None;
        self.last_resident_frame_work = None;
        self.draw_frame_inner(&[], &[], None, true, Some(service))
    }

    /// Draw one line and return CPU phases for a diagnostic benchmark.
    pub fn draw_timed(
        &mut self,
        request: LineRenderRequest<'_>,
    ) -> Result<(PresentOutcome, SurfaceTiming), RenderError> {
        self.draw_frame_timed(&[request])
    }

    /// Draw zero or more lines and return CPU phases for diagnostics.
    pub fn draw_frame_timed(
        &mut self,
        requests: &[LineRenderRequest<'_>],
    ) -> Result<(PresentOutcome, SurfaceTiming), RenderError> {
        self.draw_frame_inner(requests, &[], None, true, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_frame_inner(
        &mut self,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: Option<&[FrameSlot]>,
        timed: bool,
        service: Option<&mut FrameTextService<'_>>,
    ) -> Result<(PresentOutcome, SurfaceTiming), RenderError> {
        // A build without the text stack has no service to receive, but the
        // parameter must still have a legal type, so the alias resolves to `()`.
        #[cfg(not(all(feature = "gpu", feature = "text")))]
        let _ = service;
        #[cfg(all(feature = "gpu", feature = "text"))]
        let mut service = service;
        let started = timed.then(Instant::now);
        // A frame that encodes nothing must not leave the previous frame's
        // counters readable as if they described this one.
        self.last_line_stats = None;
        self.last_frame_stats = None;
        #[cfg(feature = "experimental-depth")]
        {
            self.last_ordered_timing = None;
        }
        if self.suspended {
            return Ok((PresentOutcome::Skipped, skipped_timing(started, None)));
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        let acquire_started = timed.then(Instant::now);
        let frame = match self.acquire() {
            Acquired::Frame(frame) => frame,
            Acquired::Skipped => {
                self.skipped_frames += 1;
                return Ok((
                    PresentOutcome::Skipped,
                    skipped_timing(started, acquire_started),
                ));
            }
            Acquired::Failed(error) => return Err(error),
        };
        let acquire = acquire_started
            .map(|time| time.elapsed())
            .unwrap_or_default();
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        #[cfg(feature = "test-hooks")]
        let text_prepare_started = timed.then(Instant::now);
        // The resident transaction opens with the frame, after acquisition: a
        // skipped frame never opens one, and the labels are staged into the same
        // encoder the lines use.
        #[cfg(all(feature = "gpu", feature = "text"))]
        let mut resident_prepared = false;
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        let mut t3_batch = match self.text_acceptance.request.take() {
            Some(request) => Some(
                self.prepare_t3_for_acceptance(
                    request,
                    service
                        .take()
                        .ok_or_else(|| RenderError::Surface("T3 requires a text service".into()))?,
                )?,
            ),
            None => None,
        };
        #[cfg(all(feature = "gpu", feature = "text"))]
        if let Some(service) = service.as_deref_mut() {
            if !self.resident_labels.is_empty() {
                let labels = std::mem::take(&mut self.resident_labels);
                let prepared = self.prepare_resident_text(service, &labels);
                self.resident_labels = labels;
                match prepared {
                    Ok(_state) => {
                        #[cfg(feature = "test-hooks")]
                        {
                            self.last_resident_frame_work =
                                Some((_state.glyph_rewrites, _state.descriptor_upload_bytes));
                        }
                    }
                    Err(error) => {
                        // A prepare rejection must not leave a stale receipt or an open transaction.
                        self.abort_resident_text();
                        return Err(RenderError::DeviceRequest(error.to_string()));
                    }
                }
                resident_prepared = true;
            }
        }

        #[cfg(feature = "test-hooks")]
        let mut text_phases = [Duration::ZERO; 3];
        #[cfg(feature = "test-hooks")]
        if let Some(start) = text_prepare_started {
            text_phases[0] = start.elapsed();
        }
        let target = LineTargetInfo {
            width: self.config.width,
            height: self.config.height,
            sample_count: self.samples,
        };
        let prepare_started = Instant::now();
        let prepared = match slots {
            Some(slots) => self.line.prepare_frame_unified(
                &self.device,
                &self.queue,
                target,
                requests,
                paths,
                slots,
            ),
            None => self.line.prepare_frame_with_paths(
                &self.device,
                &self.queue,
                target,
                requests,
                paths,
            ),
        };
        let plan = match prepared {
            Ok(plan) => plan,
            Err(error) => {
                // The frame will not reach the GPU, so the resident transaction
                // must not stay open holding staged bytes.
                #[cfg(all(feature = "gpu", feature = "text"))]
                if resident_prepared {
                    self.abort_resident_text();
                }
                return Err(error.into());
            }
        };
        let pack = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("PlotQ window line encoder"),
            });
        let compute = match self.line.encode_compute_tracked(&mut encoder, &plan) {
            Ok(compute) => compute,
            Err(error) => {
                #[cfg(all(feature = "gpu", feature = "text"))]
                if resident_prepared {
                    self.abort_resident_text();
                }
                return Err(error.into());
            }
        };
        let encoded = {
            let (attachment, resolve) = match self.multisampled.as_ref() {
                Some(multisampled) => (multisampled, Some(&view)),
                None => (&view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PlotQ window line pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: attachment,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            match self.line.encode_tracked(&mut pass, &plan) {
                Ok(encoded) => encoded,
                Err(error) => {
                    drop(pass);
                    #[cfg(all(feature = "gpu", feature = "text"))]
                    if resident_prepared {
                        self.abort_resident_text();
                    }
                    return Err(error.into());
                }
            }
        };
        self.last_frame_stats = Some(LineFrameStats {
            prepared: plan.stats(),
            compute,
            encoded,
        });
        // Text composites over what the scene passes wrote, so it encodes after
        // the line pass and before the frame's single submit. `view` is the
        // resolved attachment either way: with MSAA the line pass resolved into
        // it, without MSAA it is the pass's own target.
        #[cfg(all(feature = "gpu", feature = "text"))]
        if resident_prepared {
            #[cfg(feature = "test-hooks")]
            if timed && let Some(overlay) = self.resident_text.as_mut() {
                let start = Instant::now();
                super::resident_overlay::flush(overlay, &self.queue, &mut encoder);
                text_phases[1] = start.elapsed();
                let start = Instant::now();
                super::resident_overlay::draw(
                    overlay,
                    &self.device,
                    &self.queue,
                    &view,
                    &mut encoder,
                );
                text_phases[2] = start.elapsed();
            } else {
                self.encode_resident_text(&view, &mut encoder);
            }
            #[cfg(not(feature = "test-hooks"))]
            self.encode_resident_text(&view, &mut encoder);
        }
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        if let Some(batch) = &mut t3_batch {
            let start = timed.then(Instant::now);
            batch.encode_into(
                self.text_acceptance
                    .t3
                    .as_ref()
                    .ok_or_else(|| RenderError::Surface("T3 resources missing".into()))?,
                &mut encoder,
                &view,
            )?;
            if let Some(start) = start {
                text_phases[2] = start.elapsed();
            }
        }
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        let capture = self.capture_for_acceptance(&frame.texture, &mut encoder)?;
        let submit_started = Instant::now();
        crate::render::backends::upload_recovery::submit_upload_recovery(
            &mut self.line,
            &self.device,
            &self.queue,
        );
        self.queue.submit([encoder.finish()]);
        self.line.commit_submission_validated(&self.queue, &plan);
        // The submission is real, so the resident frame may publish. A parked
        // upload reports `published == false` and the next frame restages.
        #[cfg(all(feature = "gpu", feature = "text"))]
        if resident_prepared {
            self.finish_resident_text();
        }
        let submit = submit_started.elapsed();
        let present_started = timed.then(Instant::now);
        self.queue.present(frame);
        #[cfg(all(feature = "gpu-text", feature = "test-hooks"))]
        {
            if let Some(batch) = t3_batch {
                batch.commit_after_encode()?;
            }
            if let Some(buffer) = capture {
                self.read_capture_for_acceptance(buffer)?;
            }
        }
        let present = present_started
            .map(|time| time.elapsed())
            .unwrap_or_default();
        Ok((
            PresentOutcome::Submitted,
            SurfaceTiming {
                acquire,
                cpu: DrawCpuStages {
                    pack,
                    write: Duration::ZERO,
                    submit,
                },
                present,
                #[cfg(feature = "test-hooks")]
                text_phases,
                total: started.map(|time| time.elapsed()).unwrap_or_default(),
            },
        ))
    }
}

/// The text service a frame borrows to rasterise resident labels.
///
/// A `gpu`-only build does not compile the text stack, so the alias resolves to
/// the unit type and no call site can name a service that does not exist.
#[cfg(all(feature = "gpu", feature = "text"))]
type FrameTextService<'a> = crate::text::TextService;
#[cfg(not(all(feature = "gpu", feature = "text")))]
type FrameTextService<'a> = ();

fn skipped_timing(started: Option<Instant>, acquire_started: Option<Instant>) -> SurfaceTiming {
    SurfaceTiming {
        acquire: acquire_started
            .map(|time| time.elapsed())
            .unwrap_or_default(),
        total: started.map(|time| time.elapsed()).unwrap_or_default(),
        ..SurfaceTiming::default()
    }
}

fn check_size(device: &wgpu::Device, width: u32, height: u32) -> Result<(), RenderError> {
    let limit = device.limits().max_texture_dimension_2d;
    if width > limit || height > limit {
        return Err(RenderError::Surface(format!(
            "window size {width}x{height} exceeds device limit {limit}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{AcquireReaction, SurfaceAcquire, acquire_reaction};

    const ALL: [SurfaceAcquire; 7] = [
        SurfaceAcquire::Success,
        SurfaceAcquire::Suboptimal,
        SurfaceAcquire::Outdated,
        SurfaceAcquire::Timeout,
        SurfaceAcquire::Occluded,
        SurfaceAcquire::Lost,
        SurfaceAcquire::Validation,
    ];

    #[test]
    fn only_a_live_surface_draws_the_frame() {
        for outcome in ALL {
            let draws = matches!(acquire_reaction(outcome), AcquireReaction::Draw { .. });
            let expected = matches!(
                outcome,
                SurfaceAcquire::Success | SurfaceAcquire::Suboptimal
            );
            assert_eq!(draws, expected, "{outcome:?} draw reaction");
        }
    }

    #[test]
    fn a_skipped_frame_never_submits() {
        for outcome in ALL {
            if let AcquireReaction::Skip { .. } = acquire_reaction(outcome) {
                assert!(
                    matches!(
                        outcome,
                        SurfaceAcquire::Outdated
                            | SurfaceAcquire::Timeout
                            | SurfaceAcquire::Occluded
                    ),
                    "{outcome:?} must not skip"
                );
            }
        }
    }

    #[test]
    fn a_lost_or_invalid_surface_is_a_typed_surface_error() {
        for outcome in ALL {
            match acquire_reaction(outcome) {
                AcquireReaction::Fail(message) => {
                    assert!(
                        matches!(outcome, SurfaceAcquire::Lost | SurfaceAcquire::Validation),
                        "{outcome:?} must not fail"
                    );
                    assert!(!message.is_empty(), "{outcome:?} needs a reason");
                }
                AcquireReaction::Draw { .. } | AcquireReaction::Skip { .. } => assert!(
                    !matches!(outcome, SurfaceAcquire::Lost | SurfaceAcquire::Validation),
                    "{outcome:?} must fail"
                ),
            }
        }
    }

    #[test]
    fn only_an_outdated_or_suboptimal_surface_requests_a_reconfigure() {
        for outcome in ALL {
            let reconfigure = match acquire_reaction(outcome) {
                AcquireReaction::Draw { reconfigure } | AcquireReaction::Skip { reconfigure } => {
                    reconfigure
                }
                AcquireReaction::Fail(_) => false,
            };
            let expected = matches!(
                outcome,
                SurfaceAcquire::Suboptimal | SurfaceAcquire::Outdated
            );
            assert_eq!(reconfigure, expected, "{outcome:?} reconfigure request");
        }
    }

    #[test]
    fn a_skipped_reaction_never_claims_a_commit() {
        for outcome in ALL {
            if let AcquireReaction::Skip { .. } = acquire_reaction(outcome) {
                assert_ne!(
                    outcome,
                    SurfaceAcquire::Success,
                    "a successful acquisition must reach the encoder"
                );
            }
        }
    }
}
