//! Opt-in transparent frame executor: lifetime and presentation.
//!
//! The executor owns the resources whose lifetime spans frames and exposes the
//! frame encoding entry in [`super::encode`]. It does not own the device, queue,
//! command encoder, submission, surface or readback path.

use crate::draw::clip::ClipTarget;
use crate::render::coverage::{
    CoverageFormat, CoveragePipelines, CoveragePoolStats, CoverageTargetSpec, CoverageTargets,
    wgpu_format,
};

use super::super::layer::Background;
use super::super::present::{PresentAdapter, PresentReport, present_supported};
use super::super::{CompositeBindings, CompositePipelines, SCENE_FORMAT};
use super::scene::{SceneSubmission, SceneTarget};
use super::{ExecutorConfig, FrameError, FrameReport, ResizeAction, TargetGeometry, resize_action};

/// Whether `GX_COVERAGE_STRATEGY=product` asked for the pre-atlas sequence.
///
/// This is a diagnostic switch for an isomorphic A/B of the final product: it
/// disables only the atlas route and leaves the per-layer and sequential coverage
/// paths exactly as the byte budget decides them. It never changes the image
/// contract of either route. The environment is read once per executor, at
/// creation.
fn product_path_forced() -> bool {
    std::env::var_os("GX_COVERAGE_STRATEGY")
        .and_then(|value| value.to_str().map(|value| value == "product"))
        .unwrap_or(false)
}

/// Opt-in transparent frame executor.
///
/// Create one instance per device and target, keep it across frames, and call
/// [`Self::encode_frame`] from the caller's command encoder. The caller submits
/// and, for a window, calls [`Self::present`] before the same submit.
///
/// The default opaque path stays in `OffscreenRenderer::draw_frame_ordered` and
/// `SurfaceRenderer::draw_frame_ordered`; this executor is never selected
/// implicitly.
pub struct TransparentFrameExecutor {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) sample_count: u32,
    pub(super) background: Background,
    /// Diagnostic switch that disables the atlas route for a product A/B.
    pub(super) force_product_path: bool,
    pub(super) scene: Option<SceneTarget>,
    scene_generation: u64,
    scene_recreations: u64,
    pub(super) coverage: CoverageTargets,
    pub(super) coverage_pipelines: CoveragePipelines,
    stroke_layout: wgpu::BindGroupLayout,
    dash_layout: Option<wgpu::BindGroupLayout>,
    pub(super) composite_pipelines: CompositePipelines,
    pub(super) bindings: Option<CompositeBindings>,
    pub(super) bindings_generation: Option<u64>,
    submitted: SceneSubmission,
    present: Option<PresentAdapter>,
    pub(super) last_report: FrameReport,
}

impl TransparentFrameExecutor {
    /// Create the scene, coverage scratch, composite ring and pipelines.
    ///
    /// `stroke_layout` is the solid stroke bind group layout; `dash_layout` is
    /// the dash render layout when dash coverage is required. No per-frame
    /// resource is created here. All resource creation is validated before it
    /// is published.
    ///
    /// # Errors
    ///
    /// [`FrameError::Coverage`] for an unsupported sample count,
    /// [`FrameError::Composite`] for pipeline creation, and
    /// [`FrameError::SceneAllocation`] when the scene texture cannot be created.
    pub fn new(
        device: &wgpu::Device,
        config: ExecutorConfig,
        stroke_layout: &wgpu::BindGroupLayout,
        dash_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Result<Self, FrameError> {
        CoverageTargetSpec::new(
            config.width,
            config.height,
            config.sample_count,
            CoverageFormat::R8Unorm,
        )?;
        ClipTarget::new(config.width, config.height)?;
        let composite_pipelines = CompositePipelines::new(device, SCENE_FORMAT, 1)?;
        let coverage_pipelines =
            create_coverage_pipelines(device, stroke_layout, dash_layout, config.sample_count)?;
        let scene = SceneTarget::create(device, config.width, config.height, 1)?;
        Ok(Self {
            width: config.width,
            height: config.height,
            sample_count: config.sample_count,
            background: config.background,
            force_product_path: product_path_forced(),
            scene: Some(scene),
            scene_generation: 1,
            scene_recreations: 0,
            coverage: CoverageTargets::new(config.coverage_budget_bytes),
            coverage_pipelines,
            stroke_layout: stroke_layout.clone(),
            dash_layout: dash_layout.cloned(),
            composite_pipelines,
            bindings: None,
            bindings_generation: None,
            submitted: SceneSubmission::default(),
            present: None,
            last_report: FrameReport::default(),
        })
    }

    /// Physical scene width.
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// Physical scene height.
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Coverage sample count.
    pub const fn sample_count(&self) -> u32 {
        self.sample_count
    }

    /// Frame background.
    pub const fn background(&self) -> Background {
        self.background
    }

    /// Target identity used by [`Self::resize`].
    pub const fn target_geometry(&self) -> TargetGeometry {
        TargetGeometry {
            width: self.width,
            height: self.height,
            sample_count: self.sample_count,
        }
    }

    /// Current scene size, or `None` after [`Self::release`].
    pub fn scene_size(&self) -> Option<(u32, u32)> {
        self.scene
            .as_ref()
            .map(|scene| (scene.width(), scene.height()))
    }

    /// Scene format, always [`SCENE_FORMAT`].
    pub const fn scene_format(&self) -> wgpu::TextureFormat {
        SCENE_FORMAT
    }

    /// Encoded scene texture for the integration owner's explicit export path.
    ///
    /// This accessor does not copy, map or read pixels. The caller owns the
    /// readback authorization, staging buffer and wait; convert the returned
    /// bytes with [`super::super::export_straight_rgba`].
    pub fn scene_texture(&self) -> Option<&wgpu::Texture> {
        self.scene.as_ref().map(SceneTarget::texture)
    }

    /// Record that the current scene generation reached `Queue::submit`.
    ///
    /// The caller owns submission, so it must call this after the submit that
    /// carried [`Self::encode_frame`]. A scene that is replaced afterwards no
    /// longer matches, and export is rejected.
    pub(crate) fn mark_submitted(&mut self) {
        if let Some(scene) = self.scene.as_ref() {
            self.submitted.mark(scene.generation());
        }
    }

    /// Whether the current scene texture was submitted successfully.
    ///
    /// False before the first submit, after a failed frame that replaced the
    /// scene, and after [`Self::resize`] or [`Self::release`]. Export uses this
    /// instead of testing that a scene texture merely exists.
    pub(crate) fn scene_submitted(&self) -> bool {
        self.submitted
            .allows(self.scene.as_ref().map(SceneTarget::generation))
    }

    /// Whether a presentation adapter exists for exactly this surface format.
    ///
    /// [`Self::configure_present`] only publishes an adapter after every
    /// resource exists, so a failed configuration leaves this false and the
    /// next frame retries it. Resize and release invalidate it.
    pub(crate) fn present_ready(&self, format: wgpu::TextureFormat) -> bool {
        present_ready_for(self.present.as_ref().map(PresentAdapter::format), format)
    }

    /// Coverage allocation counters.
    pub fn coverage_pool_stats(&self) -> CoveragePoolStats {
        self.coverage.stats()
    }

    /// Coverage pipelines currently owned by the executor.
    ///
    /// The integration route builds its frame-local stroke stages from this
    /// set, so the coverage pipeline a geometry encoder draws with is the same
    /// one whose bind-group layout the executor was created with.
    pub(crate) fn coverage_pipelines(&self) -> &CoveragePipelines {
        &self.coverage_pipelines
    }

    /// Install the dash coverage stage once the dash layout exists.
    ///
    /// Dash pipelines are created lazily by the line route, so an executor
    /// created for a first frame without dash artists has no dash coverage
    /// stage. The integration route calls this after preparing a frame whose
    /// [`crate::render::line::LineFramePlan::has_dash`] is true. An already installed
    /// stage is kept; a missing layout leaves the executor unchanged and lets
    /// [`Self::encode_frame`] report the typed `DashCoverageUnavailable` error
    /// with the offending slot.
    ///
    /// # Errors
    ///
    /// [`FrameError::Coverage`] when the replacement pipelines fail validation.
    /// The previous pipeline set stays resident on failure.
    pub(crate) fn install_dash_coverage(
        &mut self,
        device: &wgpu::Device,
        dash_layout: Option<&wgpu::BindGroupLayout>,
    ) -> Result<bool, FrameError> {
        if self.coverage_pipelines.dash.is_some() {
            return Ok(false);
        }
        let Some(layout) = dash_layout else {
            return Ok(false);
        };
        let pipelines = create_coverage_pipelines(
            device,
            &self.stroke_layout,
            Some(layout),
            self.sample_count,
        )?;
        self.coverage_pipelines = pipelines;
        self.dash_layout = Some(layout.clone());
        Ok(true)
    }

    /// Report of the most recent encoded frame.
    pub const fn last_report(&self) -> FrameReport {
        self.last_report
    }

    /// Number of scene textures created so far, including release recovery.
    pub const fn scene_recreations(&self) -> u64 {
        self.scene_recreations
    }

    /// Resize the scene and, when the sample count changed, the coverage
    /// pipelines.
    ///
    /// A size change replaces the scene texture and invalidates the coverage
    /// and composite bind groups; coverage textures recreate lazily on the next
    /// frame because their cache key changed. The previous resources stay
    /// resident until every replacement exists.
    ///
    /// # Errors
    ///
    /// [`FrameError::Coverage`] for an unsupported sample count and
    /// [`FrameError::SceneAllocation`] when the replacement scene fails. On
    /// failure the old target, pipelines and bind groups remain in place.
    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        sample_count: u32,
    ) -> Result<ResizeAction, FrameError> {
        let action = resize_action(
            self.target_geometry(),
            TargetGeometry {
                width,
                height,
                sample_count,
            },
        );
        if action == ResizeAction::Unchanged {
            return Ok(action);
        }
        CoverageTargetSpec::new(width, height, sample_count, CoverageFormat::R8Unorm)?;
        let new_pipelines = if sample_count != self.sample_count {
            Some(create_coverage_pipelines(
                device,
                &self.stroke_layout,
                self.dash_layout.as_ref(),
                sample_count,
            )?)
        } else {
            None
        };
        let generation = self.next_scene_generation();
        let scene = SceneTarget::create(device, width, height, generation)?;
        self.scene = Some(scene);
        self.submitted.invalidate();
        if let Some(pipelines) = new_pipelines {
            self.coverage_pipelines = pipelines;
        }
        self.width = width;
        self.height = height;
        self.sample_count = sample_count;
        self.bindings = None;
        self.bindings_generation = None;
        self.scene_recreations = self.scene_recreations.saturating_add(1);
        Ok(action)
    }

    /// Drop every GPU handle the executor owns.
    ///
    /// Logical residency returns to zero. This does not prove that physical
    /// memory is free: an in-flight submission or a bind group copied by the
    /// driver can keep a texture alive until its last reference is released.
    pub fn release(&mut self) {
        self.bindings = None;
        self.bindings_generation = None;
        self.present = None;
        self.submitted.invalidate();
        self.coverage.release();
        self.scene = None;
    }

    /// Configure the encoded-scene to sRGB-surface adapter.
    ///
    /// The window contract requires an opaque background and an sRGB surface.
    /// A transparent frame is exported through
    /// [`super::super::export_straight_rgba`] instead.
    ///
    /// # Errors
    ///
    /// [`FrameError::Present`] when the contract or pipeline creation fails.
    pub fn configure_present(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> Result<(), FrameError> {
        present_supported(self.background, format)?;
        self.ensure_scene(device)?;
        let scene = self.scene.as_ref().ok_or(FrameError::Released)?;
        let adapter = PresentAdapter::new(device, format, scene.view(), scene.generation())?;
        self.present = Some(adapter);
        Ok(())
    }

    /// Encode one fullscreen presentation draw into an acquired surface view.
    ///
    /// Rebuilds the scene bind group when [`Self::resize`] or [`Self::release`]
    /// replaced the texture. It does not acquire, submit or present.
    ///
    /// # Errors
    ///
    /// [`FrameError::PresentNotConfigured`] before `configure_present`,
    /// [`FrameError::Present`] if the contract or bind group is invalid, and
    /// [`FrameError::Released`] without a scene.
    pub fn present(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
    ) -> Result<PresentReport, FrameError> {
        let adapter = self
            .present
            .as_mut()
            .ok_or(FrameError::PresentNotConfigured)?;
        present_supported(self.background, adapter.format())?;
        let scene = self.scene.as_ref().ok_or(FrameError::Released)?;
        let mut binding_rebuilds = 0;
        if adapter.scene_generation() != scene.generation() {
            adapter.rebind(device, scene.view(), scene.generation())?;
            binding_rebuilds = 1;
        }
        let mut report = adapter.encode(encoder, view);
        report.binding_rebuilds = binding_rebuilds;
        Ok(report)
    }

    /// Encode and submit one transparent frame.
    ///
    /// This is the offscreen convenience entry. It does not wait for completion,
    /// read pixels back or present. A window caller uses [`Self::encode_frame`]
    /// and [`Self::present`] before submitting.
    ///
    /// # Errors
    ///
    /// The same errors as [`Self::encode_frame`].
    pub fn execute(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame_order: &[u32],
        plan: &super::super::CompositePlan,
        geometry: &[Option<super::schedule::SlotGeometry<'_>>],
    ) -> Result<(wgpu::SubmissionIndex, FrameReport), FrameError> {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("GX C04 transparent frame encoder"),
        });
        let report = self.encode_frame(device, queue, &mut encoder, frame_order, plan, geometry)?;
        let submission = queue.submit([encoder.finish()]);
        self.mark_submitted();
        Ok((submission, report))
    }

    pub(super) fn ensure_scene(&mut self, device: &wgpu::Device) -> Result<(), FrameError> {
        if self.scene.is_none() {
            let generation = self.next_scene_generation();
            let scene = SceneTarget::create(device, self.width, self.height, generation)?;
            self.scene = Some(scene);
            self.submitted.invalidate();
            self.scene_recreations = self.scene_recreations.saturating_add(1);
        }
        Ok(())
    }

    pub(super) fn next_scene_generation(&mut self) -> u64 {
        self.scene_generation = self.scene_generation.wrapping_add(1);
        self.scene_generation
    }
}

fn create_coverage_pipelines(
    device: &wgpu::Device,
    stroke_layout: &wgpu::BindGroupLayout,
    dash_layout: Option<&wgpu::BindGroupLayout>,
    sample_count: u32,
) -> Result<CoveragePipelines, FrameError> {
    let format = wgpu_format(CoverageFormat::R8Unorm);
    match dash_layout {
        Some(layout) => {
            CoveragePipelines::with_dash(device, stroke_layout, layout, format, sample_count)
        }
        None => CoveragePipelines::new(device, stroke_layout, format, sample_count),
    }
    .map_err(FrameError::Coverage)
}

/// Whether the presentation adapter was published for `format`.
///
/// `configured` is the format of the adapter that actually exists, so a failed
/// `configure_present` leaves `None` and the next frame retries. Recreating the
/// executor after a resize also leaves `None`.
fn present_ready_for(configured: Option<wgpu::TextureFormat>, format: wgpu::TextureFormat) -> bool {
    match configured {
        Some(configured) => configured == format,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::present_ready_for;

    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

    #[test]
    fn present_configuration_is_retried_until_it_succeeds() {
        // New executor: no adapter.
        let mut configured = None;
        assert!(!present_ready_for(configured, FORMAT));

        // `configure_present` failed before publishing: still unconfigured, so
        // the next frame must try again instead of skipping on "executor exists".
        assert!(!present_ready_for(configured, FORMAT));

        // Retry succeeded.
        configured = Some(FORMAT);
        assert!(present_ready_for(configured, FORMAT));
        assert!(!present_ready_for(
            configured,
            wgpu::TextureFormat::Bgra8UnormSrgb
        ));

        // Resize drops the executor; the new one has no adapter yet.
        configured = None;
        assert!(!present_ready_for(configured, FORMAT));
        configured = Some(FORMAT);
        assert!(present_ready_for(configured, FORMAT));
    }
}
