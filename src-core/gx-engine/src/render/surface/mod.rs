#[cfg(feature = "experimental-composite")]
mod composite;
#[cfg(feature = "experimental-depth")]
mod depth_route;

use std::time::{Duration, Instant};

use crate::draw::frame::FrameSlot;
use crate::model::LineId;

use super::{
    DrawCpuStages, RenderError, RenderOptions, TARGET_FORMAT,
    line::{
        CurveRenderRequest, LineDrawStats, LineFrameStats, LineRenderRequest, LineRenderer,
        LineTargetInfo,
    },
    multisample_view, srgb8_to_linear,
};

/// Outcome of a request to display one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentOutcome {
    /// Drawing was submitted and presentation requested.
    Submitted,
    /// A minimized, occluded or temporarily unavailable surface skipped the frame.
    Skipped,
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
}

/// GPU-only window presentation. The host owns the window and event loop.
pub struct SurfaceRenderer<'window> {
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
    #[cfg(feature = "experimental-composite")]
    composite: Option<super::composite::TransparentFrameExecutor>,
    #[cfg(feature = "experimental-composite")]
    last_composite_report: Option<super::composite::FrameReport>,
    #[cfg(feature = "experimental-depth")]
    depth: Option<crate::render::depth::DepthRoute>,
    #[cfg(feature = "experimental-depth")]
    present_bridge: Option<crate::render::depth::DepthPresent>,
    #[cfg(feature = "experimental-depth")]
    last_depth_report: Option<crate::render::depth::DepthFrameReport>,
    #[cfg(feature = "experimental-depth")]
    transparent_strategy: crate::render::depth::TransparentStrategy,
    #[cfg(any(feature = "experimental-composite", feature = "experimental-depth"))]
    background_srgb8: [u8; 4],
}

impl<'window> SurfaceRenderer<'window> {
    /// Create the renderer for a host window with a positive initial pixel size.
    ///
    /// The surface target can own the window (for example, through an `Arc`).
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'window>>,
        options: RenderOptions,
    ) -> Result<Self, RenderError> {
        Self::new_with_arena(target, options, false)
    }

    /// Same as [`Self::new`], optionally routing solid lines through the
    /// shared storage arena.
    pub fn new_with_arena(
        target: impl Into<wgpu::SurfaceTarget<'window>>,
        options: RenderOptions,
        use_arena: bool,
    ) -> Result<Self, RenderError> {
        if options.width == 0 || options.height == 0 {
            return Err(RenderError::InvalidSize);
        }
        if options.background_srgb8[3] != 255 {
            return Err(RenderError::UnsupportedTransparency);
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
        let mut config = surface
            .get_default_config(&adapter, options.width, options.height)
            .ok_or_else(|| RenderError::Surface("adapter has no window configuration".into()))?;
        let capabilities = surface.get_capabilities(&adapter);
        let samples = options.antialiasing.sample_count();
        let supports_samples = |format| {
            samples == 1
                || adapter.get_texture_format_features(format).flags.contains(
                    wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4
                        | wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE,
                )
        };
        config.format = [TARGET_FORMAT, wgpu::TextureFormat::Bgra8UnormSrgb]
            .into_iter()
            .find(|&format| capabilities.formats.contains(&format) && supports_samples(format))
            .ok_or_else(|| {
                RenderError::Surface(format!(
                    "no supported sRGB window format for {samples} samples"
                ))
            })?;
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        config.view_formats.clear();
        config.present_mode = wgpu::PresentMode::Fifo;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("GX window renderer"),
            ..Default::default()
        }))
        .map_err(|error| RenderError::DeviceRequest(error.to_string()))?;
        check_size(&device, options.width, options.height)?;
        let line = if use_arena {
            LineRenderer::new_with_arena(&device, config.format, samples)?
        } else {
            LineRenderer::new(&device, config.format, samples)?
        };
        let multisampled = multisample_view(
            &device,
            config.format,
            options.width,
            options.height,
            samples,
        );
        surface.configure(&device, &config);
        Ok(Self {
            surface,
            config,
            device,
            queue,
            line,
            multisampled,
            samples,
            background: srgb8_to_linear(options.background_srgb8),
            suspended: false,
            reconfigure: false,
            last_line_stats: None,
            last_frame_stats: None,
            #[cfg(feature = "experimental-composite")]
            composite: None,
            #[cfg(feature = "experimental-composite")]
            last_composite_report: None,
            #[cfg(feature = "experimental-depth")]
            depth: None,
            #[cfg(feature = "experimental-depth")]
            present_bridge: None,
            #[cfg(feature = "experimental-depth")]
            last_depth_report: None,
            #[cfg(feature = "experimental-depth")]
            transparent_strategy: crate::render::depth::TransparentStrategy::default(),
            #[cfg(any(feature = "experimental-composite", feature = "experimental-depth"))]
            background_srgb8: options.background_srgb8,
        })
    }

    /// Linear background color reserved for the outer frame clear.
    ///
    /// The line route never clears a target. This accessor keeps the target
    /// property available to the single frame pass created here.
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
        self.reconfigure = false;
        #[cfg(feature = "experimental-composite")]
        {
            // The executor owns scene and coverage textures at the old size.
            // Dropping it here makes the next composite frame recreate at the
            // new size instead of composing into a stale scene.
            self.composite = None;
            self.last_composite_report = None;
        }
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
    pub fn arena_stats(&self) -> Option<crate::render::buffer_arena::ArenaStats> {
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
        self.draw_frame_inner(requests, &[], None, false)
            .map(|(outcome, _)| outcome)
    }

    /// Draw lines and paths in an explicit unified slot order with per-slot clip.
    ///
    /// One pass, one clear and one resolve are used. `slots` follows the
    /// `draw::frame::FrameSlot` rules; an empty clip skips only that slot.
    pub fn draw_frame_ordered(
        &mut self,
        lines: &[LineRenderRequest<'_>],
        paths: &[super::line::CurveRenderRequest<'_>],
        slots: &[FrameSlot],
    ) -> Result<PresentOutcome, RenderError> {
        self.draw_frame_inner(lines, paths, Some(slots), false)
            .map(|(outcome, _)| outcome)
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
        self.draw_frame_inner(requests, &[], None, true)
    }

    fn draw_frame_inner(
        &mut self,
        requests: &[LineRenderRequest<'_>],
        paths: &[CurveRenderRequest<'_>],
        slots: Option<&[FrameSlot]>,
        timed: bool,
    ) -> Result<(PresentOutcome, SurfaceTiming), RenderError> {
        let started = timed.then(Instant::now);
        if self.suspended {
            return Ok((PresentOutcome::Skipped, skipped_timing(started, None)));
        }
        if self.reconfigure {
            self.resize(self.config.width, self.config.height)?;
        }
        let acquire_started = timed.then(Instant::now);
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.reconfigure = true;
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.reconfigure = true;
                return Ok((
                    PresentOutcome::Skipped,
                    skipped_timing(started, acquire_started),
                ));
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok((
                    PresentOutcome::Skipped,
                    skipped_timing(started, acquire_started),
                ));
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                return Err(RenderError::Surface(
                    "surface lost; recreate the window renderer".into(),
                ));
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(RenderError::Surface(
                    "surface acquisition failed validation".into(),
                ));
            }
        };
        let acquire = acquire_started
            .map(|time| time.elapsed())
            .unwrap_or_default();
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let target = LineTargetInfo {
            width: self.config.width,
            height: self.config.height,
            sample_count: self.samples,
        };
        let prepare_started = Instant::now();
        let plan = match slots {
            Some(slots) => self.line.prepare_frame_unified(
                &self.device,
                &self.queue,
                target,
                requests,
                paths,
                slots,
            )?,
            None => self.line.prepare_frame_with_paths(
                &self.device,
                &self.queue,
                target,
                requests,
                paths,
            )?,
        };
        let pack = prepare_started.elapsed();
        self.last_line_stats = Some(plan.stats());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("GX window line encoder"),
            });
        let compute = self.line.encode_compute_tracked(&mut encoder, &plan)?;
        let encoded = {
            let (attachment, resolve) = match self.multisampled.as_ref() {
                Some(multisampled) => (multisampled, Some(&view)),
                None => (&view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GX window line pass"),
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
            self.line.encode_tracked(&mut pass, &plan)?
        };
        self.last_frame_stats = Some(LineFrameStats {
            prepared: plan.stats(),
            compute,
            encoded,
        });
        let submit_started = Instant::now();
        self.queue.submit([encoder.finish()]);
        self.line.commit_submission_validated(&self.queue, &plan);
        let submit = submit_started.elapsed();
        let present_started = timed.then(Instant::now);
        self.queue.present(frame);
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
                total: started.map(|time| time.elapsed()).unwrap_or_default(),
            },
        ))
    }
}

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
